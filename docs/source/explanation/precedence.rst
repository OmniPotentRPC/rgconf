===================================================
Precedence, mutability hooks, and environment rules
===================================================


Every parameter passes through a single deterministic fold from lowest to
highest layer. Higher layers override lower layers; contradictions within
the same layer are rejected immediately unless a compatibility profile defines
an explicit legacy precedence rule.

Eight precedence layers (ConfigLayer)
-------------------------------------

.. table::

    +---------+--------------------------+------------------------------------------------------------------------------------------------------------------------------+
    | Ordinal | ``ConfigLayer`` variant  | Source                                                                                                                       |
    +=========+==========================+==============================================================================================================================+
    | @0      | ``schemaDefault``        | Literal default value declared in ``\*.capnp``.                                                                              |
    +---------+--------------------------+------------------------------------------------------------------------------------------------------------------------------+
    | @1      | ``compatibilityProfile`` | Profile defaults and derived-from-unset formulas (``eonLegacyIni``, ``gpridgePaper``, etc.).                                 |
    +---------+--------------------------+------------------------------------------------------------------------------------------------------------------------------+
    | @2      | ``userGlobalToml``       | User-level configuration file (for example ``~/.config/rgconf/config.toml``).                                                |
    +---------+--------------------------+------------------------------------------------------------------------------------------------------------------------------+
    | @3      | ``projectToml``          | Project- or workspace-level configuration file.                                                                              |
    +---------+--------------------------+------------------------------------------------------------------------------------------------------------------------------+
    | @4      | ``jobConfigFile``        | Per-job INI, TOML, or JSON input file.                                                                                       |
    +---------+--------------------------+------------------------------------------------------------------------------------------------------------------------------+
    | @5      | ``environmentVar``       | ``RGCONF_*`` process environment variables.                                                                                  |
    +---------+--------------------------+------------------------------------------------------------------------------------------------------------------------------+
    | @6      | ``cliFlag``              | Command-line overrides (``386`` registered CLI flags).                                                                       |
    +---------+--------------------------+------------------------------------------------------------------------------------------------------------------------------+
    | @7      | ``liveRuntimeEdit``      | Change while the program runs, via ``apply_change``, ``apply_edit``, ``rgconf_apply_edit``, or a request through its socket. |
    +---------+--------------------------+------------------------------------------------------------------------------------------------------------------------------+

Seven provenance statuses (ValueStatus)
---------------------------------------

Each ``ResolvedField`` carries one ``ValueStatus`` explaining how its final value
was produced:

.. table::

    +----------------------+--------------------------------------------------------------------------------------------------------------------------+
    | ``ValueStatus``      | Meaning                                                                                                                  |
    +======================+==========================================================================================================================+
    | ``defaultValue``     | Unchanged Cap'n Proto literal default at ``schemaDefault``.                                                              |
    +----------------------+--------------------------------------------------------------------------------------------------------------------------+
    | ``profileDefault``   | Materialized by the active ``CompatibilityProfile`` at ``compatibilityProfile``.                                         |
    +----------------------+--------------------------------------------------------------------------------------------------------------------------+
    | ``derivedFromUnset`` | Computed from another resolved field (for example ``zoom.triggerForce`` or ``ewKMin``) because the caller left it unset. |
    +----------------------+--------------------------------------------------------------------------------------------------------------------------+
    | ``explicitlySet``    | Supplied by exactly one user layer (``userGlobalToml`` through ``cliFlag``).                                             |
    +----------------------+--------------------------------------------------------------------------------------------------------------------------+
    | ``layeredOverride``  | Supplied by multiple user layers; the highest layer won and earlier origins stay recorded in ``history``.                |
    +----------------------+--------------------------------------------------------------------------------------------------------------------------+
    | ``deprecatedAlias``  | Winning assignment arrived through a deprecated legacy alias (such as ``ci_stability_count`` or ``use_prune``).          |
    +----------------------+--------------------------------------------------------------------------------------------------------------------------+
    | ``mutatedMidRun``    | Updated after initial resolution through ``apply_change`` or ``apply_edit`` at ``liveRuntimeEdit``.                      |
    +----------------------+--------------------------------------------------------------------------------------------------------------------------+

Same-layer conflict detection
-----------------------------

Two aliases in the **same** ``ConfigLayer`` that map to the same canonical key:

- **Equal normalized values**: accepted, retaining both origins in ``history``.

- **Different normalized values**: rejected with an error naming both keys and
  values, preventing silent last-write-wins bugs inside a single file.

- **Explicit legacy exceptions** (``gpridgeLegacyToml`` only):

  - ``[run]`` wins over ``[band]`` for ``max_iterations`` and ``force_tol``.

  - ``sidpp`` wins over ``idpp`` for ``band.pathInit.method``.

Runtime mutability tiers and EditAction hooks
---------------------------------------------

Each schema field carries a ``$Common.mutability(...)`` tier enforced by
``apply_change`` and ``apply_edit``:

.. table::

    +--------------------------+-----------------------------------------------------------------------------------+--------------------------------------------------------+
    | ``MutabilityTier``       | Live edit (every other ``EditOrigin``, such as ``LiveCall`` and ``RpcControl``)   | Checkpoint restart (``EditOrigin::CheckpointRestart``) |
    +==========================+===================================================================================+========================================================+
    | ``mutableLive``          | Allowed; returns ``[EditAction::None]``.                                          | Allowed.                                               |
    +--------------------------+-----------------------------------------------------------------------------------+--------------------------------------------------------+
    | ``betweenStepsWithHook`` | Allowed; returns deterministic ``EditAction`` hooks for the solver step boundary. | Allowed.                                               |
    +--------------------------+-----------------------------------------------------------------------------------+--------------------------------------------------------+
    | ``restartOnly``          | Rejected with an error.                                                           | Allowed.                                               |
    +--------------------------+-----------------------------------------------------------------------------------+--------------------------------------------------------+

A new value has to pass the type and range checks of a value in a file, and
the rules between parameters hold afterwards. ``apply_change`` changes several
parameters together, or none of them. It returns every parameter that has
another value afterwards, so also one that follows from an assigned one by a
formula. ``apply_edit`` changes one parameter and returns that one only.

``rgconf::steer`` takes such changes from outside the program, and gives them to
it at a step boundary (:doc:`/howto/steer-a-run`).

When a ``betweenStepsWithHook`` parameter changes, the exact transition actions
follow from the canonical key:

.. table::

    +--------------------------------------------------------------------------------------------+------------------------------------------------------------------------+
    | Canonical key pattern                                                                      | Emitted ``EditAction`` hooks                                           |
    +============================================================================================+========================================================================+
    | Contains ``optimizer.method`` or ``lbfgs``                                                 | ``resetLbfgsHistory``                                                  |
    +--------------------------------------------------------------------------------------------+------------------------------------------------------------------------+
    | Contains ``preconditioner`` or ``neighbor``                                                | ``rebuildPreconditioner``                                              |
    +--------------------------------------------------------------------------------------------+------------------------------------------------------------------------+
    | Contains ``spring``, ``tangent``, ``projection``, ``climbing``, or ends with ``forceNorm`` | ``recomputeClimbingImage``                                             |
    +--------------------------------------------------------------------------------------------+------------------------------------------------------------------------+
    | Ends with ``imageCount`` or contains ``zoom``                                              | ``redistributeBandImages``                                             |
    +--------------------------------------------------------------------------------------------+------------------------------------------------------------------------+
    | Contains ``thermostat``                                                                    | ``reinitializeThermostatRng``                                          |
    +--------------------------------------------------------------------------------------------+------------------------------------------------------------------------+
    | Starts with ``potential.``                                                                 | ``reopenPotential``, ``clearForceCache``, ``resetLbfgsAfterPotential`` |
    +--------------------------------------------------------------------------------------------+------------------------------------------------------------------------+
    | Contains ``dimer`` or ``estimator``                                                        | ``reseedDimerRotation``                                                |
    +--------------------------------------------------------------------------------------------+------------------------------------------------------------------------+
    | Contains ``cell`` or ``solidState``                                                        | ``clearEndpointCache``, ``resetLbfgsAfterCell``                        |
    +--------------------------------------------------------------------------------------------+------------------------------------------------------------------------+
    | Any other ``betweenStepsWithHook`` key                                                     | ``none``                                                               |
    +--------------------------------------------------------------------------------------------+------------------------------------------------------------------------+

Environment variable naming
---------------------------

Environment variables use the prefix ``RGCONF_`` followed by the canonical key
with dots replaced by underscores and camelCase boundaries split before each
uppercase letter following a lowercase letter:

- ``band.imageCount`` -> ``RGCONF_BAND_IMAGE_COUNT`` (total image count, including
  both endpoints; by contrast, CLI ``--images`` and INI ``[Nudged Elastic Band] images``
  supply the **intermediate** count and add two).

- ``optimizer.convergence.forceToleranceEvPerAngstrom`` ->
  ``RGCONF_OPTIMIZER_CONVERGENCE_FORCE_TOLERANCE_EV_PER_ANGSTROM``.
