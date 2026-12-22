=================
Extend the schema
=================


Third-party tools and domain libraries extend ``rgconf`` without claiming
ordinals on core ``RgConf`` structs. Two mechanisms exist depending on whether
you need compile-time wire typing or dynamic passthrough keys.

Companion schema (typed wire form)
----------------------------------

A compiled companion schema -- such as ``descriptor.capnp`` (``RgDescConfig``),
``gpridge.capnp`` (``GpridgeConfig``), or ``eon.capnp`` (``EonLegacyConfig``) --
declares its own unique Cap'n Proto file ID, imports ``common.capnp`` and
``rgconf.capnp`` via relative paths, and carries its domain structs beside a
``canonical @0 :Rg.RgConf;`` field (or links into a reserved root slot when
part of the core bundle):

.. code:: capnp

    @0x9a1b2c3d4e5f6071;

    using Common = import "common.capnp";
    using Rg = import "rgconf.capnp";

    struct AcmeExtension {
      alpha @0 :Float64 = 1.5 $Common.mutability(mutableLive) $Common.meta(
        dimension = dimensionless,
        unit = none,
        bounds = (hasMinExclusive = true, minExclusive = 0.0),
        aliases = [(format = "toml", section = "acme", key = "alpha")],
        cliFlags = ["--acme-alpha"],
        doc = "Coupling coefficient for the Acme workflow."
      );
    }

    struct AcmeConfig {
      canonical @0 :Rg.RgConf;
      acme @1 :AcmeExtension;
    }

Compile companion schemas against the installed or subproject ``schemadir``:

.. code:: bash

    capnp compile -I "$(pkg-config --variable=schemadir rgconf)" -oc++ acme.capnp

In Rust, enabling ``features = ["capnp-wire"]`` on ``rgconf`` compiles all 15
bundled schemas via ``build.rs`` and re-exports them as ``rgconf::*_capnp``
modules so downstream crates can import the exact generated types without
recompiling core schemas.

Namespaced extension keys (untyped passthrough)
-----------------------------------------------

A key that no compiled companion declares is stored as a ``ThirdPartyExtension``
entry on ``RgConf.extensions`` (@39) and ``RgConfPatch.extensions`` (@24). The
canonical key format is ``ext.<namespace>.<name>``:

.. code:: ini

    [ext.acme]
    alpha = 1.5

The same namespace works in TOML under ``[ext.acme]``. The resolver preserves
the key and its provenance, marks it ``mutableLive`` so runtime ``ParamEdit``
calls succeed, and leaves unit assignment and numerical bounds checking to
the owning consumer until a companion schema is compiled.

Ordinal stability rules
-----------------------

Cap'n Proto wire compatibility relies on strict ordinal discipline:

- **Never insert a field in the middle of an existing struct.** Append new
  fields at the next unused ordinal only.

- **Never reuse a retired ordinal.** Replace removed fields with ``Void``
  placeholders (as done for retired flat rate structs on ``RgConf`` in 0.2.0)
  so old wire bytes are never decoded as a different type.

- **Preserve single-authority domains.** Do not add top-level ``refine``,
  ``thermostat``, or redundant ``potential.kind`` fields; those domains already
  have one canonical owner (see :doc:`/explanation/architecture`).

- **Use Opt presence wrappers on Patch structs.** Never add parallel
  ``hasFoo :Bool`` flags on new patch structs; ``union { unset @0 :Void; value @1 :T; }``
  makes invalid unset-with-value wire states unrepresentable.

- **Bump the schema protocol minor** whenever additive wire fields change
  negotiated capabilities (for example, ``potential.capnp`` protocol minor 8).
