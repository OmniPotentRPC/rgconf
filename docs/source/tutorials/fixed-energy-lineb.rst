==============================================
Resolve a fixed-energy tunneling path (LI-NEB)
==============================================


The eOn client selects fixed-energy line-integral nudged elastic band
(``lineb``) calculations with ``job = lineb`` in ``[Main]`` and places the seed
path and solver controls under ``[Lineb]``.

Key [Lineb] parameters
----------------------

- ``initial_path`` names the multi-frame seed band.

- ``energy`` sets the turning energy in eV. The resolver retains whether the
  caller explicitly supplied it.

- ``opt_tol`` and ``perp_tol`` are mass-weighted force tolerances in ``sqrt(eV)``.
  Each defaults to ``0.001``.

- ``beads`` selects the number of harmonic quantum TST replicas. Use ``0`` for
  the path alone, or at least ``2`` for the rate calculation.

- ``molecular`` enables rigid alignment of a free molecule.

- ``adjacent_alignment`` fits each molecular image to its predecessor. It
  requires ``molecular = true``. The default fits molecular images to the first
  image.

- ``search_model`` selects ``direct`` (default) or ``gpridge`` for the band search.
  The latter requires a solver built with gpridge support.

- ``linear_seed`` joins the two turning points with a straight band. Leave it
  ``false`` to follow the supplied seed path.

- ``projected_verlet`` selects velocity-projected Verlet for band optimization.

- ``interpolated_force_clock`` selects velocity Verlet on the interpolated
  tangential force for the imaginary-time period and bead positions. The
  default uses quadrature.

- ``interpolated_hessian`` selects image Hessians for the rate prefactor. The
  default computes curvature at the beads.

- ``image_hessian_step`` sets the finite-difference displacement in Angstrom
  for image Hessians. Zero selects the solver default.

- ``endpoint_convergence`` applies ``opt_tol`` to the endpoints and ``perp_tol`` to
  the interior images.

- ``endpoint_kappa`` fixes the endpoint force coefficient in ``1 / sqrt(eV)``.
  Zero selects the gradient-normalized coefficient based on ``endpoint_scale``.

- ``result_cache`` points to a RocksDB directory so eOn records computed and
  cache-served evaluations separately and supports warm restarts.

Resolve examples/lineb.ini from the CLI
---------------------------------------

Run the bundled example from the repository root:

.. code:: bash

    rgconf resolve --profile eonLegacyIni --ini examples/lineb.ini

The output resolves ``lineb.energyEv=0.25`` and ``lineb.beads=0``, both marked
``explicitlySet`` from ``examples/lineb.ini``, along with ``runtime.job=lineb`` and
``runtime.temperatureK=200``.

Override any ``[Lineb]`` setting on the command line using ``--lineb-*`` flags
at the ``cliFlag`` layer (higher precedence than ``jobConfigFile``):

.. code:: bash

    rgconf resolve \
      --profile eonLegacyIni \
      --ini examples/lineb.ini \
      --lineb-beads 16 \
      --lineb-interpolated-force-clock true

Inspect bounds and units for any LI-NEB field with ``rgconf describe``:

.. code:: bash

    rgconf describe lineb.imageHessianStep
    rgconf describe lineb.optTol

Resolve LI-NEB fields from Python
---------------------------------

Host integrations that want only the typed LI-NEB subset (keeping GP fit
iterations independent of the band inner proposal budget) call
``resolve_lineb_ini_fields``:

.. code:: python

    from rgconf import resolve_lineb_ini_fields

    fields = resolve_lineb_ini_fields(
        "eonLegacyIni",
        """[Lineb]
    search_model = gpridge
    interpolated_force_clock = true

    [GPR Dimer]
    gpr_jitter_variance = 0.03

    [band]
    max_inner_iter = 6

    [MorsePt]
    cutoff = 5
    """,
    )
    assert fields["lineb.searchModel"] == "gpridge"
    assert fields["lineb.interpolatedForceClock"] is True
    assert fields["gpridge.bandExtensions.maxInnerIterations"] == 6
    assert fields["surrogateGp.maxIterations"] == 400
    assert fields["surrogateGp.jitterVariance"] == 0.03

The C11 ABI exposes the same scoped resolvers via
``rgconf_resolve_lineb_ini_fields_json`` and
``rgconf_resolve_lineb_sections_json`` in ``include/rgconf.h``.
