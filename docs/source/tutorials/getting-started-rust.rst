=========================
Getting started with Rust
=========================


The ``rgconf`` crate provides the deterministic 8-layer resolver, CODATA 2018
unit converter, runtime ``ParamEdit`` mutability hooks, RFC 9162 transparency
log, and optional generated Cap'n Proto wire modules for all 15 bundled
schemas.

Add rgconf to Cargo.toml
------------------------

Add ``rgconf`` without wire codegen if you only need text resolution, catalog
introspection, and provenance:

.. code:: toml

    [dependencies]
    rgconf = "0.7"

Enable the ``capnp-wire`` feature when your crate reads or writes framed binary
Cap'n Proto messages against the bundled schemas (requires ``capnp`` on ``PATH``
at build time):

.. code:: toml

    [dependencies]
    rgconf = { version = "0.7", features = ["capnp-wire"] }
    capnp = "0.20"

The feature ``capnp-wire`` also has ``rgconf::archive``, the signed archive of a
run. The feature ``steer`` includes it and adds the socket through which a
program can be steered while it runs, on Unix.

Resolve layered inputs
----------------------

Create a ``Resolver`` with a ``Profile``, merge one or more input layers
(``merge_ini``, ``merge_toml``, ``merge_json``, ``merge_env``, ``merge_args``), and
call ``resolve()``:

.. code:: rust

    use rgconf::{ConfigLayer, Profile, Resolver};

    fn main() -> Result<(), rgconf::Error> {
        let mut resolver = Resolver::new(Profile::EonLegacyIni);

        resolver.merge_ini(
            ConfigLayer::JobConfigFile,
            "[Optimizer]\nconverged_force = 0.03\n[Nudged Elastic Band]\nimages = 7\n",
            "client.ini",
        )?;
        resolver.merge_env([("RGCONF_BAND_IMAGE_COUNT", "11")])?;

        let resolution = resolver.resolve()?;
        let images = resolution.require("band.imageCount")?;
        assert_eq!(images.value.to_string(), "11");
        assert_eq!(images.status.name(), "layeredOverride");
        assert_eq!(images.layer, ConfigLayer::EnvironmentVar);

        let band_tol = resolution.require("band.convergence.forceToleranceEvPerAngstrom")?;
        assert_eq!(band_tol.value.to_string(), "0.03");
        assert_eq!(band_tol.status.name(), "derivedFromUnset");
        Ok(())
    }

Each ``ResolvedField`` carries ``value``, ``status`` (``ValueStatus``), ``layer``
(``ConfigLayer``), ``origin``, ``line``, ``via``, ``history``, ``unit``, ``mutability``,
``deprecated``, and ``type_name``. Call ``resolution.values_json()`` for a flat
key-value JSON map or ``resolution.detailed_json()`` for the full provenance
envelope.

Apply runtime edits and record RFC 9162 provenance
--------------------------------------------------

Live parameter updates go through ``apply_edit``. Fields marked ``restartOnly``
reject ``EditOrigin::LiveCall`` and require ``EditOrigin::CheckpointRestart``.
Fields marked ``betweenStepsWithHook`` return deterministic ``EditAction`` hooks
for the solver loop to execute between iterations:

.. code:: rust

    use rgconf::{
        apply_edit, ConfigLayer, EditAction, EditOrigin, ParamValue, Profile, ProvenanceLog, Resolver,
    };

    fn update_and_audit() -> Result<(), rgconf::Error> {
        let mut resolver = Resolver::new(Profile::RgconfCanonical);
        resolver.merge_toml(
            ConfigLayer::JobConfigFile,
            "[band]\nnimages = 7\n",
            "job.toml",
        )?;
        let mut resolution = resolver.resolve()?;

        // Live edit on a betweenStepsWithHook key returns transition hooks.
        let edit = apply_edit(
            &mut resolution,
            "band.spring.constantEvPerAngstrom2",
            ParamValue::Float(5.0),
            EditOrigin::LiveCall,
        )?;
        assert!(edit.actions.contains(&EditAction::RecomputeClimbingImage));

        // Append initial snapshot and edit record to an RFC 9162 log.
        let mut log = ProvenanceLog::open()?;
        log.append_config(&resolution)?;
        log.append_edit(&edit)?;
        assert!(log.root_matches_rfc9162());
        assert!(log.inclusion_ok(0));
        Ok(())
    }

``apply_change`` changes several parameters together, or none of them, and also
returns those that follow from the new ones by a formula. This log is in
memory; ``ProvenanceLog::on`` opens one in a directory or a pack file. To keep the
log of a run on the disk and sign it, see :doc:`/howto/archive-a-run`.
To let a user change the parameters from outside, see
:doc:`/howto/steer-a-run`.

Write one log from several processes
------------------------------------

``ProvenanceLog::on`` keeps every other writer out until the log is dropped. When
several processes record into one log, each of them opens it with
``ProvenanceLog::shared``. A writer then has the log for one change at a time, and
its records go behind what the others have written:

.. code:: rust

    use rfc9162_tiles::PackStore;
    use rgconf::provenance::{record_bytes, SharedAppend};
    use rgconf::ProvenanceLog;
    use std::time::Duration;

    fn record_start(worker: u32) -> Result<u64, Box<dyn std::error::Error>> {
        let pack = PackStore::open_shared("run.log")?;
        let mut log = ProvenanceLog::shared(pack, Duration::from_secs(60))?;
        let key = format!("worker.{worker}");
        Ok(log.append_shared(&record_bytes("worker", &key, b"started"))?)
    }

``append_shared`` gives the index of the entry in the log of all writers. A
writer that does not get the log within the given time returns an error.
``ProvenanceLog::seal`` and ``ProvenanceLog::checkpoint`` cover the records of every
writer.

- The stores are in the crate ``rfc9162-tiles``, and its version has to be the one
  that ``rgconf`` builds with, 0.15.

- A pack has to be opened with ``PackStore::open_shared``. The writers lock the empty
  files ``run.log.turn`` and ``run.log.turn.next`` beside it, which stay there. A
  directory is opened with ``PosixStore::open``, as for one writer.

- When a writer is killed, the next one on the same machine goes on behind the
  last change that was complete.

- The writers can run on several machines with a common network file system, when
  its locks work; on one that grants a lock to everyone who asks, records get
  lost. The locks of a writer that was killed on another machine stay until
  somebody who knows that it is gone removes them: the one beside a pack with
  ``PackStore::break_lock``, and ``.state/treeState.lock`` in the log with
  ``TileStore::delete``.

- Windows and Solaris do not have the lock that this needs. There a shared log in
  files is an error.

Convert physical units with CODATA 2018 constants
-------------------------------------------------

Use ``rgconf::convert`` and ``rgconf::convert_stress`` to translate values across
compatible physical dimensions without magic literals:

.. code:: rust

    use rgconf::{convert, convert_stress, StressSign, Unit};

    fn convert_units() -> Result<(), rgconf::Error> {
        let _force_ev_a = convert(
            0.001,
            Unit::HartreePerBohr,
            Unit::EvPerAngstrom,
        )?;
        let _stress_gpa = convert_stress(
            0.01,
            Unit::EvPerAngstrom3,
            StressSign::CauchyPositiveTensile,
            Unit::Gpa,
            StressSign::VirialPositiveCompressive,
        )?;
        Ok(())
    }

Decode Cap'n Proto patch overlays (capnp-wire)
----------------------------------------------

With ``features = ["capnp-wire"]`` enabled, ``rgconf`` compiles and re-exports all
15 bundled schemas as Rust modules (``rgconf::common_capnp``,
``rgconf::optimizer_capnp``, ``rgconf::band_capnp``, ``rgconf::descriptor_capnp``,
``rgconf::gpridge_capnp``, ``rgconf::eon_capnp``, ``rgconf::potential_capnp``,
``rgconf::rate_capnp``, ``rgconf::rgconf_capnp``, and siblings).

Solvers like ``rgmin`` and ``rgsaddle`` decode ``\*Patch`` structs rather than full
resolved structs so unset fields preserve crate-local defaults:

.. code:: rust

    #[cfg(feature = "capnp-wire")]
    fn overlay_optimizer_patch(
        reader: rgconf::optimizer_capnp::optimizer_patch::Reader<'_>,
        max_move: &mut f64,
    ) -> capnp::Result<()> {
        use rgconf::common_capnp::opt_float64;

        if reader.has_max_atom_move_angstrom() {
            if let opt_float64::Value(v) = reader.get_max_atom_move_angstrom()?.which()? {
                *max_move = v;
            }
        }
        Ok(())
    }

See :doc:`/howto/ecosystem-integration` for the full pattern used
across the 13 consolidated repositories, and :doc:`/reference/schemas`
for the complete list of exported wire modules.
