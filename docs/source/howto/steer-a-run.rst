=============================
Steer a program while it runs
=============================


A program that uses ``rgconf::steer`` answers between two of its steps. The user
who started it can look at its parameters, change them, pause it, and have a
checkpoint written. It listens at a Unix socket, and only to processes of the
same user.

A new value gets the same checks, and the same message when it is refused, as
in a configuration file. A change that is accepted is in the signed log of the
run before the answer comes. :doc:`/howto/archive-a-run` says how to
read that log.

Install the command
-------------------

The build needs the Cap'n Proto compiler ``capnp`` on ``PATH``. Steering works on
Unix only.

.. code:: bash

    cargo install --locked rgconf-cli --features steer

Start a program
---------------

The repository has an example that relaxes 13 Lennard-Jones atoms. The
parameter ``serve.controlUnixSocket`` says where it listens. Without a path a run
cannot be steered.

.. code:: bash

    openssl genpkey -algorithm ed25519 -out run.pem
    cargo run -p rgconf --features steer --example steered_minimization -- \
      --archive "$PWD/run" --key run.pem --pause \
      --set serve.controlUnixSocket="$PWD/run.sock"

It writes its number, its key and its socket, and because of ``--pause`` it waits
before the first step:

.. code:: text

    run f078d4f8-416a-4f78-bb07-f71639e9f15f
    key rgconf.omnipotent.rpc/run/f078d4f8-416a-4f78-bb07-f71639e9f15f+14e194c7+AZFFiDEmnjNDa3Tcg+enzuHaoJ4GtnnSdZSWWfWwSu+j
    socket /work/lj13/run.sock

Keep the line with the key. It tells later whether an archive comes from this
run.

Look at the parameters
----------------------

.. code:: bash

    rgconf steer run.sock snapshot

.. code:: text

    paused at step 0.0 after 1 force evaluation
    log rgconf.omnipotent.rpc/run/f078d4f8-416a-4f78-bb07-f71639e9f15f with 4 entries, root i2CLmQuIBeQd9g+K/mYjucQxisxcjm1BN7X73BBAqfE=
    key rgconf.omnipotent.rpc/run/f078d4f8-416a-4f78-bb07-f71639e9f15f+14e194c7+AZFFiDEmnjNDa3Tcg+enzuHaoJ4GtnnSdZSWWfWwSu+j
    band.spring.ewKMinEvPerAngstrom2=0.5
    band.zoom.triggerForceEvPerAngstrom=0.1
    lineb.optTolSqrtEv=0.001
    lineb.perpTolSqrtEv=0.001
    potential.arm=lj
    serve.controlUnixSocket=/work/lj13/run.sock

The list has the parameters that differ from the default of the schema.
``snapshot`` with the names of parameters shows these and nothing else. A
snapshot shows the last step boundary and does not wait for the next one.

Change parameters
-----------------

.. code:: bash

    rgconf steer run.sock set optimizer.maxAtomMoveAngstrom=0.02 \
      --reason "the atoms jump too far"

.. code:: text

    step 0.0 after 1 force evaluation: optimizer.maxAtomMoveAngstrom from 0.2 to 0.02 (userRpcControl, ada: the atoms jump too far)
    step 0.0 after 1 force evaluation: processSearch.minimizationOffsetAngstrom from 0.2 to 0.02 (derived:optimizer.maxAtomMoveAngstrom)

The second parameter follows from the first one, so it changes too. ``set`` takes
several ``KEY=VALUE`` pairs and changes all of them or none. ``unset KEY`` takes a
parameter back to its default, or to the value that follows from the others.

A change that is refused leaves the run as it was, and the command ends with
exit code 1:

.. table::

    +--------------------------------------+-------------------------------------------------------------------------------------------------------+
    | Asked for                            | Answer                                                                                                |
    +======================================+=======================================================================================================+
    | ``optimizer.maxAtomMoveAngstrom=-1`` | ``CLI:1:1: optimizer.maxAtomMoveAngstrom: value -1 is not above the exclusive minimum 0``             |
    +--------------------------------------+-------------------------------------------------------------------------------------------------------+
    | ``runtime.job=dynamics``             | ```runtime.job` is restartOnly and cannot change during a live run``                                  |
    +--------------------------------------+-------------------------------------------------------------------------------------------------------+
    | ``band.imageCount=9``                | ``CLI:1:1: band.imageCount: this program does not take another value of the parameter while it runs`` |
    +--------------------------------------+-------------------------------------------------------------------------------------------------------+

Pause, save and go on
---------------------

.. code:: bash

    rgconf steer run.sock pause
    rgconf steer run.sock checkpoint saved
    rgconf steer run.sock resume

``checkpoint`` makes a directory with a complete archive of the run so far, and
with the files that the program can start again from. The example does that with

.. code:: bash

    cargo run -p rgconf --features steer --example steered_minimization -- \
      --restart saved --archive "$PWD/again"

and comes to the same energy, to the last digit, as the run that went on.

Options of the command
----------------------

.. table::

    +--------------------+---------------------------------------------------------------------------------------------------------------+
    | Option             | Meaning                                                                                                       |
    +====================+===============================================================================================================+
    | ``--reason TEXT``  | Why the parameters change. It goes into the log. For ``set`` and ``unset``.                                   |
    +--------------------+---------------------------------------------------------------------------------------------------------------+
    | ``--at ITERATION`` | Waits for this outer iteration before the change. For ``set`` and ``unset``.                                  |
    +--------------------+---------------------------------------------------------------------------------------------------------------+
    | ``--wait SECONDS`` | Gives up after this time and takes the request back. Otherwise the command waits for as long as a step takes. |
    +--------------------+---------------------------------------------------------------------------------------------------------------+
    | ``--key LINE``     | A key that may sign the log of the run. Without one, the command believes the key that the run names.         |
    +--------------------+---------------------------------------------------------------------------------------------------------------+

Make a program steerable
------------------------

The program implements ``Host`` and calls ``Steering::boundary`` between two steps.
All methods of ``Host`` run in the thread that calls ``boundary``, so they need no
lock.

.. code:: rust

    use rgconf::archive::{run_origin, Position, RunInputs, Signer};
    use rgconf::steer::{Host, Steering};
    use rgconf::{Edit, EditAction, Error, ParamValue, Resolution};

    const MAX_MOVE: &str = "optimizer.maxAtomMoveAngstrom";

    struct Solver {
        steps: u64,
        max_move: f64,
        // The atoms, the forces, the history of the optimizer.
    }

    impl Host for Solver {
        fn position(&self) -> Position {
            Position {
                outer_iteration: self.steps,
                ..Position::default()
            }
        }

        // The parameters that the solver looks at again.
        fn can_change(&self, key: &str) -> bool {
            key == MAX_MOVE
        }

        // Takes over a change. An error refuses it.
        fn apply(&mut self, _: &[Edit], run: &Resolution) -> Result<Vec<EditAction>, Error> {
            match run.require(MAX_MOVE)?.value {
                ParamValue::Float(value) => self.max_move = value,
                ref other => return Err(Error::message(format!("{MAX_MOVE} is {other}"))),
            }
            Ok(Vec::new())
        }
    }

    fn compute(
        mut solver: Solver,
        run: Resolution,
        uuid: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let signer = Signer::from_pem_file(&run_origin(uuid)?, "run.pem".as_ref())?;
        let mut steering = Steering::begin("run", &RunInputs::new(uuid), run, signer)?;
        steering.serve(&solver)?;
        loop {
            steering.boundary(&mut solver)?;
            if solver.is_done() {
                break;
            }
            solver.step();
        }
        steering.finish()?;
        Ok(())
    }

- Each ``Edit`` names in ``actions`` what its change calls for, such as
  ``ResetLbfgsHistory``. ``apply`` gives back what the program has done, and the log
  keeps that.

- ``Host::state`` and ``Host::restart_files`` have an empty default. The first one
  goes into the log with each change, the second one into a checkpoint.

- A hook of the program itself changes parameters with ``Steering::change``.

- ``Steering::with_longest_pause`` ends a pause that everybody has forgotten.

- Of a parallel program one process serves, and passes a change on to the others
  in ``Host::apply``.

``crates/rgconf-core/examples/steered_minimization/`` has the whole program.

Call it from another language
-----------------------------

What goes over the socket is the interface ``RuntimeControl`` in
``provenance.capnp``, so every language with Cap'n Proto RPC can call it. In
Python with ``pycapnp``, and with the schemas of an installed ``rgconf``:

.. code:: python

    import asyncio
    import subprocess

    import capnp

    schema = subprocess.check_output(
        ["pkg-config", "--variable=schemadir", "rgconf"], text=True
    ).strip()
    provenance = capnp.load(f"{schema}/provenance.capnp")
    root = capnp.load(f"{schema}/rgconf.capnp")


    async def main():
        stream = await capnp.AsyncIoStream.create_unix_connection(path="run.sock")
        run = capnp.TwoPartyClient(stream).bootstrap().cast_as(provenance.RuntimeControl)

        now = await run.getSnapshot()
        print("step", now.outerIteration)

        patch = root.RgConfPatch.new_message()
        patch.optimizer.maxAtomMoveAngstrom.value = 0.05
        answer = await run.applyPatch(
            patchBytes=patch.to_bytes(),
            actor="ada",
            reason="far from the minimum",
            applyAtIteration=0,
        )
        if not answer.accepted:
            print(answer.message)
        for edit in answer.appliedEdits:
            print(edit.canonicalKey, edit.oldValue.float64Val, edit.newValue.float64Val)


    asyncio.run(capnp.run(main()))

A parameter that has no member of its own in ``RgConfPatch`` is set through its
key in ``RgConfPatch.assignments``. The Rust client ``rgconf::steer::Client`` also
checks what the run says about its log: the signature, that the log has only
grown, and that the change is in it.

Limits
------

- A change, a pause and a checkpoint wait for the next step boundary.

- A run serves at most 64 callers at a time and 64 requests that wait for a step
  boundary. It keeps at most 64 patches for a later iteration.

- A patch has at most 1 MiB, with its name and its reason.

- The socket is on the machine of the run. On a cluster, log in to that node.

- The path of a socket has room for about 100 characters.

- A run that was killed leaves its socket file. The next run with the same path
  replaces it.

- The part of the program is in the Rust crate only. The C ABI and the Python
  module do not have it.
