===========================
Bundled Cap'n Proto schemas
===========================


``rgconf`` bundles 15 Cap'n Proto schemas under
``crates/rgconf-core/schema/``. Together they define 1,803 canonical parameters
across 45 domains, 1,151 INI/TOML/JSON aliases, and 386 CLI flags.

All 15 bundled schema files
---------------------------

.. table::

    +-----------------------+-------------------------+---------+-------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | Schema file           | Cap'n Proto file ID     | Structs | Enums | Primary role and consumers                                                                                                                                                         |
    +=======================+=========================+=========+=======+====================================================================================================================================================================================+
    | ``band.capnp``        | ``@0xd782940f9a21b305`` |      25 |     9 | NEB, climbing image, springs, geodesic/SIDPP path init, zoom, ``BandMetricConfig`` (@16), LI-NEB (``rgsaddle``, ``gpridge``, ``eOn``).                                             |
    +-----------------------+-------------------------+---------+-------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``common.capnp``      | ``@0xd782940f9a21b301`` |      28 |     8 | ``SchemaVersion``, ``CompatibilityProfile``, ``DimensionKind``, ``CanonicalUnit``, ``FieldMeta``, ``Opt*`` presence wrappers, ``CellConfig``, ``NeighborListConfig``.              |
    +-----------------------+-------------------------+---------+-------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``convergence.capnp`` | ``@0xd782940f9a21b302`` |       3 |     1 | ``ForceNorm``, ``ConvergenceCriteria``, ``ConvergencePatch`` shared by optimizer, band, and saddle search (``rgmin``, ``rgsaddle``).                                               |
    +-----------------------+-------------------------+---------+-------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``descriptor.capnp``  | ``@0x9c4e7f2a8b1d3051`` |      18 |     5 | Companion ``RgDescConfig``: SOAP, ACE (``aceNu3``), inverse-distance/Morse pair, Steinhardt, pullback (``rgdesc``, ``rgsaddle``, ``eOn``).                                         |
    +-----------------------+-------------------------+---------+-------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``dynamics.capnp``    | ``@0xd782940f9a21b308`` |      30 |     5 | MD integrators, thermostats, instanton, AKMC, coarse graining, basin hopping, replica exchange, TAD, hyperdynamics, ``amsel`` (``eOn``, ``rgflux``).                               |
    +-----------------------+-------------------------+---------+-------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``eon.capnp``         | ``@0x9e0a4c71d28f5b31`` |       9 |     0 | Companion ``EonLegacyConfig`` (``RgConf.eonLegacy`` @46): Paths, Communicator, Distributed Replica, AMS, ASE calculators, SocketNWChemPot, MPI layout (``eOn``).                   |
    +-----------------------+-------------------------+---------+-------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``gpridge.capnp``     | ``@0xdb9dd5c47d0cf5a1`` |       5 |     4 | Companion ``GpridgeConfig``: ``GpridgeBandExtensions``, ``VibrationalStencil``, ``GpridgeRunConfig``, ``LegacyDimerWireExtras``, ``GpridgeDeprecated`` (``gpridge``).              |
    +-----------------------+-------------------------+---------+-------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``minmode.capnp``     | ``@0xd782940f9a21b306`` |      25 |     5 | Minimum-mode following, dimer, Lanczos, GPR dimer, ARTn, growing string, IRC, saddle search (``rgsaddle``, ``gpridge``, ``eOn``).                                                  |
    +-----------------------+-------------------------+---------+-------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``optimizer.capnp``   | ``@0xd782940f9a21b303`` |      41 |    12 | L-BFGS, FIRE/FIRE2, CG, QuickMin, SD, ODE12r, RTR, SAMM, preconditioners, line searches, handoff (``rgmin``, ``rgsaddle``, ``eOn``).                                               |
    +-----------------------+-------------------------+---------+-------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``potential.capnp``   | ``@0xbd1f89fa17369103`` |     133 |    27 | Authoritative potentials RPC & config schema (protocol minor 8): LJ, Morse, EAM table, CPMD, LAMMPS, NWChem, ORCA, QMCPACK, metatomic, UMA, plugin (``rgpot``, 5 shims).           |
    +-----------------------+-------------------------+---------+-------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``provenance.capnp``  | ``@0xd782940f9a21b309`` |      18 |     9 | ``ConfigLayer``, ``ValueStatus``, provenance records, RFC 9162 log records, the archive of a run (``HydratedRunArchive``), steering (``RuntimeControl``), ``ThirdPartyExtension``. |
    +-----------------------+-------------------------+---------+-------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``rate.capnp``        | ``@0xd782940f9a21b30c`` |      94 |     9 | Flux and rate calculators: ``PafiConfig``, ``BennettChandlerConfig``, ``OhTstConfig``, ``HyperplaneTiConfig``, ``FfsConfig`` and patches (``rgflux``).                             |
    +-----------------------+-------------------------+---------+-------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``refine.capnp``      | ``@0xd782940f9a21b304`` |      13 |     3 | Handoff and refinement triggers: OCI-NEB, MMF/dimer refinement, saddle refinement (``rgsaddle``, ``gpridge``, ``eOn``).                                                            |
    +-----------------------+-------------------------+---------+-------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``rgconf.capnp``      | ``@0xd782940f9a21b30a`` |      15 |     3 | Root ``RgConf`` and presence-aware ``RgConfPatch``, ``JobKind`` (32 jobs), ``RuntimeConfig``, ``extensions`` (@39), ``eonLegacy`` (@46), ``RgConfPatch.assignments`` (@32).        |
    +-----------------------+-------------------------+---------+-------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``surrogate.capnp``   | ``@0xd782940f9a21b30b`` |      24 |    10 | GP surrogate kernels, SCG/Adam/prior controls, uncertainty, acquisition, trust region, linear algebra, CUTLASS plugin (``gpridge``).                                               |
    +-----------------------+-------------------------+---------+-------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+

Catalog domain distribution (1,803 parameters across 45 domains)
----------------------------------------------------------------

Top 15 domains by canonical parameter count (inspected directly from
``rgconf_catalog_json()``):

.. table::

    +---------------------+-----------------+----------------------+
    | Domain prefix       | Parameter count | Primary schema       |
    +=====================+=================+======================+
    | ``potential``       |             378 | ``potential.capnp``  |
    +---------------------+-----------------+----------------------+
    | ``saddleSearch``    |             330 | ``minmode.capnp``    |
    +---------------------+-----------------+----------------------+
    | ``band``            |             242 | ``band.capnp``       |
    +---------------------+-----------------+----------------------+
    | ``instanton``       |             119 | ``dynamics.capnp``   |
    +---------------------+-----------------+----------------------+
    | ``optimizer``       |             115 | ``optimizer.capnp``  |
    +---------------------+-----------------+----------------------+
    | ``ohTst``           |              90 | ``rate.capnp``       |
    +---------------------+-----------------+----------------------+
    | ``eonLegacy``       |              51 | ``eon.capnp``        |
    +---------------------+-----------------+----------------------+
    | ``surrogateGp``     |              46 | ``surrogate.capnp``  |
    +---------------------+-----------------+----------------------+
    | ``descriptor``      |              43 | ``descriptor.capnp`` |
    +---------------------+-----------------+----------------------+
    | ``pafi``            |              43 | ``rate.capnp``       |
    +---------------------+-----------------+----------------------+
    | ``bennettChandler`` |              33 | ``rate.capnp``       |
    +---------------------+-----------------+----------------------+
    | ``lineb``           |              26 | ``dynamics.capnp``   |
    +---------------------+-----------------+----------------------+
    | ``dynamics``        |              22 | ``dynamics.capnp``   |
    +---------------------+-----------------+----------------------+
    | ``runtime``         |              20 | ``rgconf.capnp``     |
    +---------------------+-----------------+----------------------+
    | ``gpridge``         |              19 | ``gpridge.capnp``    |
    +---------------------+-----------------+----------------------+

The remaining 30 domains contribute 226 parameters (``basinHopping`` 18,
``coarseGraining`` 14, ``hyperplaneTi`` 14, ``amsel`` 12, ``prefactor`` 12, ``units`` 12,
``trust`` 11, ``ffs`` 10, ``acquisition`` 9, ``akmc`` 9, ``structureComparison`` 9,
``hyperdynamics`` 8, ``serve`` 8, ``uncertainty`` 8, ``conIo`` 7, ``kdb`` 7,
``replicaExchange`` 7, ``debug`` 6, ``hessian`` 6, ``linearAlgebra`` 6, ``pullback`` 6,
``bgsd`` 5, ``parallelReplica`` 5, ``processSearch`` 4, ``recycling`` 3,
``schemaVersion`` 3, ``tad`` 3, ``ira`` 2, ``activeProfile`` 1, ``rateSchema`` 1).

Rust capnp-wire modules
-----------------------

Enabling ``features = ["capnp-wire"]`` on the ``rgconf`` crate compiles all 15
schemas at build time via ``capnpc`` 0.20 and exports one module per schema:

- ``rgconf::band_capnp``

- ``rgconf::common_capnp``

- ``rgconf::convergence_capnp``

- ``rgconf::descriptor_capnp``

- ``rgconf::dynamics_capnp``

- ``rgconf::eon_capnp``

- ``rgconf::gpridge_capnp``

- ``rgconf::minmode_capnp``

- ``rgconf::optimizer_capnp``

- ``rgconf::potential_capnp``

- ``rgconf::provenance_capnp``

- ``rgconf::rate_capnp``

- ``rgconf::refine_capnp``

- ``rgconf::rgconf_capnp``

- ``rgconf::surrogate_capnp``

Meson rgconf-schema dependency variables
----------------------------------------

Both ``meson.override_dependency('rgconf-schema', ...)`` (available with
``-Dschema_only=true`` and zero Rust/Cargo toolchain) and installed ``rgconf.pc``
expose schema paths:

.. table::

    +----------------------+------------------------------------------------------------------------------------------------+
    | Variable             | Value in subproject / install                                                                  |
    +======================+================================================================================================+
    | ``schemadir``        | ``<subproject>/crates/rgconf-core/schema`` (or ``${datadir}/rgconf/schema`` via ``rgconf.pc``) |
    +----------------------+------------------------------------------------------------------------------------------------+
    | ``potential_schema`` | ``<schemadir>/potential.capnp``                                                                |
    +----------------------+------------------------------------------------------------------------------------------------+
    | ``common_schema``    | ``<schemadir>/common.capnp``                                                                   |
    +----------------------+------------------------------------------------------------------------------------------------+
    | ``gpridge_schema``   | ``<schemadir>/gpridge.capnp``                                                                  |
    +----------------------+------------------------------------------------------------------------------------------------+
    | ``eon_schema``       | ``<schemadir>/eon.capnp``                                                                      |
    +----------------------+------------------------------------------------------------------------------------------------+
