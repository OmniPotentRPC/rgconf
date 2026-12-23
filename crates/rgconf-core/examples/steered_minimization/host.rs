// Copyright 2023--present rgconf developers

//! A computation that can be steered: 13 atoms with the Lennard-Jones potential go
//! downhill until the forces on them are small. ε is 1 eV and σ is 1 Å.

use rgconf::archive::{Artifact, ArtifactRole, Position};
use rgconf::steer::Host;
use rgconf::{Edit, EditAction, Error, ParamValue, Resolution};
use std::array::from_fn;
use std::fmt::Write;

/// The longest way of an atom in one step.
pub const MAX_MOVE: &str = "optimizer.maxAtomMoveAngstrom";
/// The largest force on an atom at which the atoms count as relaxed.
pub const TOLERANCE: &str = "optimizer.convergence.forceToleranceEvPerAngstrom";

/// The way of an atom for a force of 1 eV/Å, in Å. The stiffest mode of the relaxed
/// atoms has 593 eV/Å², so the steps shrink as long as this is below 2/593.
const DOWNHILL: f64 = 0.0015;

/// The distance of the shell from the atom in the middle at the start, in Å. The relaxed
/// one is 1.082.
const SHELL: f64 = 0.85;

/// How far the atoms are out of symmetry at the start, in Å.
const DISTORTION: f64 = 0.05;

type Vector = [f64; 3];

pub struct Minimization {
    atoms: Vec<Vector>,
    forces: Vec<Vector>,
    energy: f64,
    steps: u64,
    evaluations: u64,
    max_move: f64,
    tolerance: f64,
}

impl Minimization {
    /// Starts from an icosahedron that is too small.
    pub fn start(run: &Resolution) -> Result<Self, Error> {
        let golden = (1.0 + 5_f64.sqrt()) / 2.0;
        let mut atoms = vec![[0.0; 3]];
        for one in [-1.0, 1.0] {
            for other in [-golden, golden] {
                atoms.extend([[0.0, one, other], [one, other, 0.0], [other, 0.0, one]]);
            }
        }
        let scale = SHELL / (1.0 + golden * golden).sqrt();
        for (index, atom) in atoms.iter_mut().enumerate() {
            *atom = atom.map(|x| x * scale);
            atom[index % 3] += DISTORTION * (index as f64 / 6.0 - 1.0);
        }
        Self::from_atoms(atoms, run)
    }

    /// Starts from atoms that [`Minimization::text`] has written.
    pub fn restart(text: &str, run: &Resolution) -> Result<Self, Error> {
        let atom = |line: &str| {
            let mut words = line.split_whitespace().skip(1).map(str::parse);
            match [words.next(), words.next(), words.next()] {
                [Some(Ok(x)), Some(Ok(y)), Some(Ok(z))] => Ok([x, y, z]),
                _ => Err(Error::message(format!("`{line}` is not an atom"))),
            }
        };
        let atoms: Result<_, Error> = text.lines().skip(2).map(atom).collect();
        Self::from_atoms(atoms?, run)
    }

    fn from_atoms(atoms: Vec<Vector>, run: &Resolution) -> Result<Self, Error> {
        let (energy, forces) = lennard_jones(&atoms);
        let mut start = Self {
            atoms,
            forces,
            energy,
            steps: 0,
            evaluations: 1,
            max_move: 0.0,
            tolerance: 0.0,
        };
        start.configure(run)?;
        Ok(start)
    }

    fn configure(&mut self, run: &Resolution) -> Result<(), Error> {
        let number = |key| match run.require(key)?.value {
            ParamValue::Float(value) => Ok(value),
            ref other => Err(Error::message(format!("`{key}` is {other}"))),
        };
        (self.max_move, self.tolerance) = (number(MAX_MOVE)?, number(TOLERANCE)?);
        Ok(())
    }

    pub fn is_relaxed(&self) -> bool {
        self.max_force() <= self.tolerance
    }

    /// Moves the atoms along the forces.
    pub fn step(&mut self) {
        // All moves are scaled together, so their direction stays the one of the forces.
        let scale = DOWNHILL.min(self.max_move / self.max_force());
        for (atom, force) in self.atoms.iter_mut().zip(&self.forces) {
            *atom = from_fn(|axis| atom[axis] + scale * force[axis]);
        }
        (self.energy, self.forces) = lennard_jones(&self.atoms);
        self.steps += 1;
        self.evaluations += 1;
    }

    pub fn max_force(&self) -> f64 {
        self.forces.iter().map(length).fold(0.0, f64::max)
    }

    pub fn energy(&self) -> f64 {
        self.energy
    }

    /// The atoms in the XYZ format. A number has all digits that it needs to be read as
    /// the same number again.
    pub fn text(&self) -> String {
        let mut text = format!("{}\nenergy {} eV\n", self.atoms.len(), self.energy);
        for [x, y, z] in &self.atoms {
            let _ = writeln!(text, "Ar {x} {y} {z}");
        }
        text
    }
}

impl Host for Minimization {
    fn position(&self) -> Position {
        Position {
            outer_iteration: self.steps,
            inner_step: 0,
            force_evaluations: self.evaluations,
        }
    }

    fn can_change(&self, key: &str) -> bool {
        [MAX_MOVE, TOLERANCE].contains(&key)
    }

    fn apply(&mut self, _: &[Edit], run: &Resolution) -> Result<Vec<EditAction>, Error> {
        self.configure(run)?;
        // A step does not depend on those before it, so there is nothing to reset.
        Ok(Vec::new())
    }

    fn state(&self) -> Option<Vec<u8>> {
        Some(self.text().into_bytes())
    }

    fn restart_files(&mut self) -> Result<Vec<Artifact>, Error> {
        let atoms = self.text().into_bytes();
        let file = Artifact::bytes(ArtifactRole::CheckpointState, "atoms.xyz", atoms);
        Ok(vec![file.with_media_type("chemical/x-xyz")])
    }
}

/// The energy of the atoms and the forces on them.
fn lennard_jones(atoms: &[Vector]) -> (f64, Vec<Vector>) {
    let mut energy = 0.0;
    let mut forces = vec![[0.0; 3]; atoms.len()];
    for one in 1..atoms.len() {
        for other in 0..one {
            let apart: Vector = from_fn(|axis| atoms[one][axis] - atoms[other][axis]);
            let inverse = 1.0 / length(&apart).powi(2);
            let sixth = inverse.powi(3);
            energy += 4.0 * sixth * (sixth - 1.0);
            let push = 24.0 * inverse * sixth * (2.0 * sixth - 1.0);
            for (axis, apart) in apart.iter().enumerate() {
                forces[one][axis] += push * apart;
                forces[other][axis] -= push * apart;
            }
        }
    }
    (energy, forces)
}

fn length(of: &Vector) -> f64 {
    of.iter().map(|x| x * x).sum::<f64>().sqrt()
}
