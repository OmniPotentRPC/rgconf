===========================
Usage & Adoption Statistics
===========================


Public, aggregate adoption and distribution metrics for ``rgconf`` are refreshed automatically each week from public registry and scholarly APIs.
Machine-readable snapshot (including longitudinal history): `stats.json <https://rgconf.rgoswami.me/_static/stats.json>`__.

.. note::

   **Privacy guarantee**: ``rgconf``, ``rgconf-cli``, and ``rgconf-c-abi`` contain **zero** runtime telemetry and never phone home. All figures below come exclusively from public package registries (crates.io, PyPI), GitHub, and cookieless Antics documentation aggregates.

.. list-table:: Adoption Summary
   :header-rows: 1
   :widths: auto

   * - Metric
     - Value
     - Scope
   * - **Total Downloads**
     - **8,076**
     - crates.io + PyPI + GitHub
   * - **GitHub Community**
     - **0 stars | 1 forks**
     - 2 releases (v0.3.0)
   * - **Scholarly Citations**
     - **0**
     - 0 tracked DOI(s)
   * - **Docs Traffic (30d)**
     - **179 views**
     - 65 visitor-days (Antics)

.. figure:: /_static/adoption_summary.svg
   :alt: Bar chart of rgconf cumulative downloads by distribution channel
   :align: center
   :width: 100%

   Cumulative tracked downloads as of 2026-12-21 UTC (updated weekly via GitHub Actions).

Package Registries & Releases
-----------------------------

.. table::

    +------------------------------------------------------------------------+---------------------------------+------------+-----------------+-------------------------+
    | Channel                                                                | Package / Artifact              | Latest     | Total Downloads | Recent / Notes          |
    +========================================================================+=================================+============+=================+=========================+
    | `crates.io <https://crates.io/crates/rgconf>`__                        | ``rgconf``                      | ``0.6.0``  |           1,844 | 1,844 (90d), 6 versions |
    +------------------------------------------------------------------------+---------------------------------+------------+-----------------+-------------------------+
    | `crates.io <https://crates.io/crates/rgconf-cli>`__                    | ``rgconf-cli``                  | ``0.6.0``  |              16 | 16 (90d), 6 versions    |
    +------------------------------------------------------------------------+---------------------------------+------------+-----------------+-------------------------+
    | `crates.io <https://crates.io/crates/rgconf-c-abi>`__                  | ``rgconf-c-abi``                | ``0.6.0``  |              18 | 18 (90d), 6 versions    |
    +------------------------------------------------------------------------+---------------------------------+------------+-----------------+-------------------------+
    | `PyPI <https://pypi.org/project/rgconf/>`__                            | ``rgconf``                      | ``0.6.0``  |           6,198 | 6,198 (30d), 6 releases |
    +------------------------------------------------------------------------+---------------------------------+------------+-----------------+-------------------------+
    | `GitHub Releases <https://github.com/OmniPotentRPC/rgconf/releases>`__ | ``Release assets & installers`` | ``v0.3.0`` |               0 | 2 tagged releases       |
    +------------------------------------------------------------------------+---------------------------------+------------+-----------------+-------------------------+

Documentation Traffic
---------------------

Documentation pages on ``rgconf.rgoswami.me`` use cookieless, privacy-respecting `Antics <https://antics.turtletech.us/>`__ analytics. View the live read-only public dashboard: `Antics public dashboard <https://antics.turtletech.us/share/5ac462bf-08f2-4287-a936-c76936fe96a6>`__.

.. table::

    +-----------------------+-------+
    | Metric (30d snapshot) | Count |
    +=======================+=======+
    | Visitor-days          |    65 |
    +-----------------------+-------+
    | Pageviews             |   179 |
    +-----------------------+-------+

.. table::

    +-------------------------+--------------+-----------+
    | Top Documentation Pages | Visitor-days | Pageviews |
    +=========================+==============+===========+
    | ``Crawler``             |           33 |       133 |
    +-------------------------+--------------+-----------+
    | ``/``                   |           21 |        44 |
    +-------------------------+--------------+-----------+
    | ``/home.html``          |            1 |         2 |
    +-------------------------+--------------+-----------+

Updating These Statistics
-------------------------

This page and ``docs/source/_static/stats.json`` are regenerated automatically each week by ``.github/workflows/update_stats.yml`` using ``TurtleTech-ehf/meerkat``.
Last updated: **2026-12-21T14:04:45Z**.
