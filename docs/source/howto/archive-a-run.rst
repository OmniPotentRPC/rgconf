=========================
Keep the archive of a run
=========================


The archive of a run says what the run computed with, and what changed on the
way. Everything in it is an entry of one append-only log after RFC 9162, and
the run signs the log. A part that somebody changes, removes or adds later
does not fit the signature any more.

What is in it
-------------

- Every parameter, with the layer, the file and the line that its value comes
  from.

- Every change of a parameter while the program ran: the step, the old and the
  new value, who asked for it and why, what the program did for it, and the
  state after it when the program gives one.

- The software, the machine and the command line, and the environment variables
  that begin with ``RGCONF_``, ``RGPKGS_``, ``RGPOT_``, ``OMP_``, ``MKL_``, ``OPENBLAS_``,
  ``CUDA_`` and ``SLURM_``.

- The input files, and the files that each checkpoint can start again from.

The value of a secret, such as a token in the environment, is ``redacted``. A
file goes in as it is, so a file with a password in it does not belong there.

An archive is a directory:

.. table::

    +-------------------------+-------------------------------------------------------------------------------------------------------+
    | Path                    | Content                                                                                               |
    +=========================+=======================================================================================================+
    | ``repro/.sidecar/pack`` | The log, and the bytes of every file up to 64 MiB.                                                    |
    +-------------------------+-------------------------------------------------------------------------------------------------------+
    | ``repro/archive.bin``   | All of it in one message, ``HydratedRunArchive`` in ``provenance.capnp``, with a proof for each part. |
    +-------------------------+-------------------------------------------------------------------------------------------------------+
    | ``artifacts/sha256/``   | The longer files, each under its SHA-256.                                                             |
    +-------------------------+-------------------------------------------------------------------------------------------------------+

Check an archive
----------------

The build of the command needs the Cap'n Proto compiler ``capnp`` on ``PATH``.

.. code:: bash

    cargo install --locked rgconf-cli --features archive
    rgconf archive verify run --key "$KEY"

``KEY`` is the line with the key that the run has shown at its start. The run
below is the example of :doc:`/howto/steer-a-run`.

.. code:: text

    run c41f04fb-253a-4f98-9b66-421e553f45ea
    started 2026-12-23T08:24:01Z
    profile rgconfCanonical
    artifact reactantStructure start.xyz, 656 bytes, sha256 9276587f11e8bc248c6393e1183ddf43ada90dae672dc18ab6bfdb78b49a4566
    edit step 0.0 after 1 force evaluation: optimizer.maxAtomMoveAngstrom from 0.2 to 0.02 (userRpcControl, ada: the atoms jump too far)
    edit step 0.0 after 1 force evaluation: processSearch.minimizationOffsetAngstrom from 0.2 to 0.02 (derived:optimizer.maxAtomMoveAngstrom)
    log rgconf.omnipotent.rpc/run/c41f04fb-253a-4f98-9b66-421e553f45ea with 7 entries, root frF6A575Zu7n1xX9axXwyQCzTuRWxSzxF6U2kTnNgmA=
    key rgconf.omnipotent.rpc/run/c41f04fb-253a-4f98-9b66-421e553f45ea+f38bbaec+AV7Y4T3+hOMQAyC6+oYSlrFlPKLbONqsAO6LPZ9HfXRo

The command looks at the signatures, at the proof of each part, at the hash of
each file, and whether each change starts from the value before it. It ends
with exit code 1 when something is wrong:

.. table::

    +--------------------------------------------------+-------------------------------------------------------------------+
    | What happened                                    | Message                                                           |
    +==================================================+===================================================================+
    | Another run, or somebody else, wrote the archive | ``rfc9162 log: tiles: signature: no trusted key signed the note`` |
    +--------------------------------------------------+-------------------------------------------------------------------+
    | The message was changed                          | ``run archive: the message says something else than the log``     |
    +--------------------------------------------------+-------------------------------------------------------------------+

Without ``--key`` the archive names its key itself. The check then says that all
of it was written by one hand, and not by whose.

Complete the archive of a run that stopped
------------------------------------------

A change is in the log, on the disk and signed, before the program goes on
with it. The message ``repro/archive.bin`` is written at the start, at a
checkpoint and at the end. After a run that was killed the message is behind
the log, and ``verify`` says so:

.. code:: text

    rgconf: the log has 3 more entries; `rgconf archive hydrate run` takes them into the archive

.. code:: bash

    rgconf archive hydrate run

This needs no key, because the log has its own signature.

Write one from a program
------------------------

The feature ``capnp-wire`` of the crate ``rgconf`` has the module
``rgconf::archive``. A program that can be steered has an archive already, and
needs none of this.

.. code:: rust

    use rgconf::archive::{
        run_origin, Artifact, ArtifactRole, Occasion, Position, RunArchive, RunInputs, Signer,
    };
    use rgconf::input::assign_key;
    use rgconf::{apply_change, ConfigLayer, EditOrigin, ParamValue, Profile, Resolver};

    fn compute(uuid: &str) -> Result<(), Box<dyn std::error::Error>> {
        let mut resolver = Resolver::new(Profile::RgconfCanonical);
        let job = std::fs::read_to_string("job.toml")?;
        resolver.merge_toml(ConfigLayer::JobConfigFile, &job, "job.toml")?;
        let mut run = resolver.resolve()?;

        let atoms = Artifact::file(ArtifactRole::ReactantStructure, "start.con", "start.con");
        let inputs = RunInputs::new(uuid)
            .with_config_files(["job.toml"])
            .with_args(std::env::args())
            .with_environment(std::env::vars())
            .with_artifacts(vec![atoms]);
        let signer = Signer::from_pem_file(&run_origin(uuid)?, "run.pem".as_ref())?;
        let mut archive = RunArchive::begin("run", &inputs, &run, signer)?;

        // The program computes. At step 40 it takes shorter steps.
        let position = Position {
            outer_iteration: 40,
            ..Position::default()
        };
        let shorter = ParamValue::Float(0.05);
        let shorter = assign_key("optimizer.maxAtomMoveAngstrom", shorter, "trust radius", 1)?;
        let edits = apply_change(&mut run, &[shorter], EditOrigin::TrustRadiusAdapt)?;
        let occasion = Occasion::new(position, "trust radius", "the energy went up");
        archive.record(&edits, &occasion)?;

        archive.finish()?;
        Ok(())
    }

- The key is an Ed25519 key. ``openssl genpkey -algorithm ed25519 -out run.pem``
  makes one. A program can also make up a key that it forgets at the end: then
  nobody can add to the log later. Whoever checks the archive needs the line
  with the public key, ``archive.key().to_text()``, in both cases.

- ``rgconf::archive::cyclonedx_manifest`` turns a CycloneDX document into the
  list of software for ``RunInputs::with_sbom``.

- ``RunArchive::checkpoint`` writes a complete archive of the run so far to
  another directory, together with the files to start again from.

Start again from a checkpoint
-----------------------------

.. code:: rust

    use rgconf::archive::{ArtifactRole, RunInputs, RunRecord, Verifier};
    use rgconf::{ConfigLayer, Resolution, Resolver};

    fn restart(
        uuid: &str,
        key: Verifier,
        args: &[String],
    ) -> Result<(Resolution, Vec<u8>, RunInputs), Box<dyn std::error::Error>> {
        let before = RunRecord::open("saved", &[key])?;

        let mut resolver = Resolver::new(before.profile);
        resolver.merge_assignments(ConfigLayer::UserGlobalToml, before.assignments()?)?;
        resolver.merge_args(args)?;

        let mut files = before.artifacts.iter();
        let atoms = files.rfind(|file| file.role == ArtifactRole::CheckpointState);
        let atoms = before.bytes(atoms.ok_or("the archive has no checkpoint in it")?)?;

        let inputs = RunInputs::new(uuid).with_parent(&before);
        Ok((resolver.resolve()?, atoms, inputs))
    }

``assignments`` has the parameters that a user or a change had given a value. In
a low layer they give way to what the new command line says. With
``with_parent`` the archive of the new run has the signed checkpoint of the run
that it continues.

Read it from another language
-----------------------------

``repro/archive.bin`` has the standard framing of a Cap'n Proto stream, so every
language with Cap'n Proto reads it. The compiler shows it as text:

.. code:: bash

    capnp decode -I "$(pkg-config --variable=schemadir rgconf)" \
      "$(pkg-config --variable=schemadir rgconf)/provenance.capnp" \
      HydratedRunArchive < run/repro/archive.bin
