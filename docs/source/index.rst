======
rgconf
======


.. raw:: html

   <div class="rgconf-hero">
     <img class="rgconf-hero-logo rgconf-hero-logo-dark" src="_static/logo-dark.svg" alt="rgconf -- Cap'n Proto Configuration Single Source of Truth" />
     <img class="rgconf-hero-logo rgconf-hero-logo-light" src="_static/logo-light.svg" alt="rgconf -- Cap'n Proto Configuration Single Source of Truth" />
     <p class="rgconf-hero-lead">
       Single-source Cap'n Proto configuration schema, 8-layer deterministic parameter resolver,
       and RFC 9162 provenance log for the OmniPotentRPC and TheochemUI ecosystem.
       Folds schema defaults, compatibility profiles, INI/TOML/JSON files, environment variables,
       CLI flags, and live runtime edits with full parity across Rust, C11 ABI 0.2.0, Python,
       Meson, and CLI.
     </p>
     <div class="rgconf-hero-pills">
       <span>v0.8.0</span>
       <span>15 Cap'n Proto Schemas</span>
       <span>1,803 Parameters</span>
       <span>RFC 9162 Provenance</span>
       <span>Rust / C11 / Python / CLI</span>
     </div>
     <div class="rgconf-hero-actions">
       <a class="rgconf-btn rgconf-btn-primary" href="tutorials/resolve.html">Quickstart Tutorial</a>
       <a class="rgconf-btn rgconf-btn-ghost" href="howto/ecosystem-integration.html">Ecosystem Integration</a>
       <a class="rgconf-btn rgconf-btn-ghost" href="reference/schemas.html">Schema Reference</a>
     </div>
   </div>

   <div class="rgconf-metrics" aria-label="Verified v0.8.0 schema and resolver metrics">
     <div class="rgconf-metric-card">
       <div class="rgconf-metric-value">15 schemas</div>
       <div class="rgconf-metric-label">Bundled Cap'n Proto SSoT</div>
       <div class="rgconf-metric-sub">45 domains; protocol minor 9; zero parallel schema drift</div>
     </div>
     <div class="rgconf-metric-card">
       <div class="rgconf-metric-value">1,803 keys</div>
       <div class="rgconf-metric-label">Catalog &amp; Aliases</div>
       <div class="rgconf-metric-sub">1,151 INI/TOML aliases, 386 CLI flags, 33 CODATA units</div>
     </div>
     <div class="rgconf-metric-card">
       <div class="rgconf-metric-value">8 layers</div>
       <div class="rgconf-metric-label">Deterministic Precedence</div>
       <div class="rgconf-metric-sub">6 profiles, live ParamEdit hooks, RFC 9162 inclusion proofs</div>
     </div>
     <div class="rgconf-metric-card">
       <div class="rgconf-metric-value">13 repos</div>
       <div class="rgconf-metric-label">Polyglot Ecosystem</div>
       <div class="rgconf-metric-sub">Rust capnp-wire, C11 ABI 0.2.0, Python PyO3, Meson schema_only</div>
     </div>
   </div>

Every resolved parameter retains its exact origin, source alias, precedence
layer, physical unit, and mutability tier, and can be audited in an RFC 9162
Merkle transparency log.

Direct answers to common questions
----------------------------------

Evaluating ``rgconf`` for a solver crate, C/C++ engine shim, or legacy INI/TOML
driver? Read :doc:`/explanation/architecture`, or jump straight to a
question:

.. raw:: html

   <div class="rgconf-qa-grid">
     <a class="rgconf-qa-card" href="explanation/architecture.html#why-ssot">
       <p class="rgconf-qa-q">Why one Cap'n Proto schema instead of per-repo configs?</p>
       <p class="rgconf-qa-a">Eliminates silent default drift and conflicting unit conventions across 13 repositories. One 15-file schema defines 1,803 typed parameters, 1,151 aliases, and 6 compatibility profiles.</p>
     </a>
     <a class="rgconf-qa-card" href="explanation/architecture.html#schema-only-meson">
       <p class="rgconf-qa-q">Does a C++ or Fortran consumer need Cargo for the schemas?</p>
       <p class="rgconf-qa-a">No. Passing <code>schema_only=true</code> to the Meson wrap exports <code>rgconf-schema</code> (<code>schemadir</code>, <code>potential_schema</code>, <code>common_schema</code>, <code>gpridge_schema</code>, <code>eon_schema</code>) without invoking Cargo or rustc.</p>
     </a>
     <a class="rgconf-qa-card" href="explanation/architecture.html#patch-overlay">
       <p class="rgconf-qa-q">How do Rust solvers keep crate-local defaults?</p>
       <p class="rgconf-qa-a">Enable <code>features = ["capnp-wire"]</code> and decode presence-aware <code>*Patch</code> structs using <code>Opt*</code> unions (<code>unset</code> vs <code>value</code>). Unset arms leave crate defaults untouched.</p>
     </a>
     <a class="rgconf-qa-card" href="explanation/architecture.html#potentials-schema-migration">
       <p class="rgconf-qa-q">What happened to potentials-schema and eon-schema?</p>
       <p class="rgconf-qa-a">Consolidated into <code>potential.capnp</code> + <code>common.capnp</code> (protocol minor 9) and <code>eon.capnp</code> plus catalog aliases. Legacy INI and TOML job files keep loading through profiles.</p>
     </a>
   </div>

Capabilities
------------

.. grid:: 1 2 3 3
   :gutter: 3

   .. grid-item-card:: 1. Cap'n Proto SSoT
      :link: reference/schemas
      :link-type: doc

      15 bundled ``.capnp`` schemas (45 domains, 1,803 parameters) enforcing
      single-authority ownership with strict ordinal stability and ``Opt*``
      presence wrappers.

   .. grid-item-card:: 2. 8-Layer Precedence & Profiles
      :link: explanation/precedence
      :link-type: doc

      Deterministic fold across schema defaults, 6 compatibility profiles,
      global/project/job files, ``RGCONF_*`` env vars, 386 CLI flags, and live
      ``ParamEdit`` updates.

   .. grid-item-card:: 3. RFC 9162 Provenance
      :link: tutorials/resolve
      :link-type: doc

      Every resolved field, CycloneDX SBOM component, archive digest, and
      runtime edit appends to ``rfc9162_log::Store`` with verifiable Merkle
      inclusion proofs.

   .. grid-item-card:: 4. C11 ABI 0.2.0 & Meson
      :link: tutorials/getting-started-python-c
      :link-type: doc

      16 C11 functions in ``include/rgconf.h``, ``pkg-config`` metadata, and
      Cargo-free ``schema_only=true`` Meson wraps for C/C++ engine shims.

   .. grid-item-card:: 5. Python PyO3 & CLI
      :link: tutorials/getting-started-python-c
      :link-type: doc

      Native PyO3 ``rgconf._core`` extension with automatic ``ctypes`` fallback
      to ``librgconf_c_abi``. CLI subcommands are in the quickstart tutorial.

   .. grid-item-card:: 6. Companion Extensions
      :link: howto/extend-schema
      :link-type: doc

      Extend cleanly via typed companion schemas (``descriptor.capnp``,
      ``gpridge.capnp``, ``eon.capnp``) or ``ext.<namespace>.<name>`` passthrough
      keys without forking core ordinals.

   .. grid-item-card:: 7. Archive of a Run
      :link: howto/archive-a-run
      :link-type: doc

      Parameters, software, input files and every change of a run in one
      signed log, with a proof for each part and a command that checks it.

   .. grid-item-card:: 8. Steering
      :link: howto/steer-a-run
      :link-type: doc

      Look at a program while it runs, change its parameters, pause it and
      have checkpoints written, through a Unix socket of the same user.

Quickstart
----------

.. tab-set::

   .. tab-item:: CLI

      .. code-block:: bash

         cargo install --locked rgconf-cli --version 0.8.0

         # Resolve an eOn INI file and verify the RFC 9162 inclusion proof
         rgconf resolve --profile eonLegacyIni --ini examples/lineb.ini
         rgconf explain --profile eonLegacyIni --ini examples/lineb.ini
         rgconf describe band.imageCount

   .. tab-item:: Rust

      .. code-block:: rust

         use rgconf::{ConfigLayer, Profile, Resolver};

         fn main() -> Result<(), rgconf::Error> {
             let mut resolver = Resolver::new(Profile::EonLegacyIni);
             resolver.merge_ini(
                 ConfigLayer::JobConfigFile,
                 "[Optimizer]\nconverged_force = 0.03\n",
                 "client.ini",
             )?;
             let res = resolver.resolve()?;
             assert_eq!(
                 res.require("band.convergence.forceToleranceEvPerAngstrom")?
                     .value
                     .to_string(),
                 "0.03"
             );
             Ok(())
         }

   .. tab-item:: Python

      .. code-block:: python

         from rgconf import resolve_toml_with_cli

         detailed = resolve_toml_with_cli(
             "gpridgeLegacyToml",
             '[run]\nmax_iterations = 25\n[oracle]\npotential = "lj"\n',
             ["--max-iterations", "77"],
             "gpr.toml",
         )
         assert detailed["fields"]["band.convergence.maxIterations"]["value"] == 77
         assert detailed["fields"]["band.convergence.maxIterations"]["layer"] == "cliFlag"

   .. tab-item:: C11 / Meson

      .. code-block:: meson

         # Cargo-free schema wrap for C/C++ potential shims
         rgconf_schema = dependency(
           'rgconf-schema',
           fallback: ['rgconf', 'rgconf_schema_dep'],
           default_options: ['schema_only=true'],
         )
         potential_capnp = rgconf_schema.get_variable('potential_schema')

Documentation map
-----------------

.. toctree::
   :maxdepth: 2
   :caption: Tutorials

   tutorials/resolve
   tutorials/getting-started-rust
   tutorials/getting-started-python-c
   tutorials/fixed-energy-lineb

.. toctree::
   :maxdepth: 2
   :caption: How-to guides

   howto/ecosystem-integration
   howto/extend-schema
   howto/archive-a-run
   howto/steer-a-run
   howto/deprecation

.. toctree::
   :maxdepth: 2
   :caption: Reference

   reference/schemas
   reference/parameters
   reference/source-parameter-map

.. toctree::
   :maxdepth: 2
   :caption: Explanation

   explanation/architecture
   explanation/precedence
   explanation/upstream

.. toctree::
   :maxdepth: 1
   :caption: Project

   stats
   changelog
   citation
