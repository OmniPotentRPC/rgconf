==================================
Resolve a client file with the CLI
==================================


This tutorial walks through resolving an eOn INI file, a gpridge TOML file,
and CLI overrides with the ``rgconf`` command-line program, then checking the
RFC 9162 inclusion proof and inspecting parameter metadata.

Install the CLI
---------------

Install the 0.6.0 binary from crates.io (or from a local checkout with
``cargo install --locked --path crates/rgconf-cli``):

.. code:: bash

    cargo install --locked rgconf-cli --version 0.6.0

Write an eOn INI client file
----------------------------

Create ``client.ini`` with legacy eOn sections:

.. code:: ini

    [Main]
    job = minimization
    temperature = 300

    [Optimizer]
    opt_method = cg
    converged_force = 0.03
    max_move = 0.2

    [Refine]
    opt_method = fire
    threshold = 0.2

    [Nudged Elastic Band]
    images = 7

``images`` counts intermediate images only. The ``total_from_intermediate_plus_2``
transform adds the two endpoints, so ``7`` resolves to ``band.imageCount=9``.

Resolve non-default fields
--------------------------

Run ``rgconf resolve`` with the ``eonLegacyIni`` compatibility profile:

.. code:: bash

    rgconf resolve --profile eonLegacyIni --ini client.ini

``rgconf resolve`` prints the active profile followed by every parameter whose
status differs from ``defaultValue``, showing its resolved value, ``ValueStatus``,
and origin:

- ``optimizer.convergence.forceToleranceEvPerAngstrom=0.03`` is marked
  ``explicitlySet`` from ``client.ini``.

- ``band.convergence.forceToleranceEvPerAngstrom=0.03`` is marked
  ``derivedFromUnset``, because ``eonLegacyIni`` inherits the optimizer force
  tolerance when no band tolerance is specified.

- ``[Refine]`` is routed to ``optimizer.handoff.*`` because ``runtime.job`` is
  ``minimization``. Setting ``job = nudged_elastic_band`` routes the same section
  to ``band.refine.handoff.*``.

Use ``rgconf validate`` with the same flags when you want the same resolution
and bounds check in CI scripts.

Resolve a gpridge TOML file
---------------------------

The same binary resolves TOML job files under ``gpridgeLegacyToml`` or
``gpridgePaper``:

.. code:: toml

    [run]
    max_iterations = 150
    output = "neb_out.h5"

    [band]
    nimages = 8
    force_tol = 0.05

    [oracle]
    potential = "lj"

.. code:: bash

    rgconf resolve --profile gpridgeLegacyToml --toml gpr.toml

When a TOML file sets both ``[band] max_iterations`` and ``[run] max_iterations``,
the ``gpridgeLegacyToml`` profile gives ``[run]`` precedence over ``[band]`` rather
than raising a same-layer conflict error.

Ask for an RFC 9162 inclusion proof
-----------------------------------

Run ``rgconf explain`` to emit all 1,623 resolved fields (including untouched
``defaultValue`` entries), append them to an in-memory ``rfc9162_log::Store``,
and verify the Merkle inclusion proof of the first leaf:

.. code:: bash

    rgconf explain --profile eonLegacyIni --ini client.ini

The final line confirms the cryptographic audit:

.. code:: text

    provenance leaves 1624 inclusion ok

Leaf 0 records the active profile header (``profile eonLegacyIni``), followed
by one leaf per canonical parameter (1,624 leaves = 1 header + 1,623
parameters). The command fails with a non-zero exit
code if ``log.root_matches_rfc9162()`` or ``rfc9162::verify_inclusion`` fails.

Inspect schema metadata with describe
-------------------------------------

Use ``rgconf describe <canonical-key>`` to query the compiled catalog for a
field's type, documentation, physical unit, numeric bounds, and CLI flags:

.. code:: bash

    rgconf describe band.imageCount
    rgconf describe lineb.imageHessianStep

Next steps
----------

- Embed the resolver directly in Rust:
  :doc:`/tutorials/getting-started-rust`.

- Call the Python bindings or the C11 ABI 0.2.0:
  :doc:`/tutorials/getting-started-python-c`.

- Walk through fixed-energy tunneling paths:
  :doc:`/tutorials/fixed-energy-lineb`.
