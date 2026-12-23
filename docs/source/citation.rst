====================
Citation and license
====================


``rgconf`` is released under the MIT license. Machine-readable citation and
software metadata live in ``CITATION.cff`` and ``codemeta.json`` at the root of
the repository.

BibTeX
------

.. code:: bibtex

    @software{goswami_rgconf_2026,
      author       = {Goswami, Rohit},
      title        = {{rgconf}: Layered Cap'n Proto Configuration Single Source of Truth and RFC 9162 Provenance},
      version      = {0.8.0},
      year         = {2026},
      month        = dec,
      license      = {MIT},
      url          = {https://rgconf.rgoswami.me},
      repository   = {https://github.com/OmniPotentRPC/rgconf}
    }

``rgconf cite --bibtex`` prints this ``goswami_rgconf_2026`` entry and the
``rfc9162_ct`` entry stored in ``citations.toml``.

Packages and repositories
-------------------------

.. table::

    +---------------------------+-----------------------------------------------------------+
    | Surface                   | Distribution                                              |
    +===========================+===========================================================+
    | Source repository         | ``https://github.com/OmniPotentRPC/rgconf``               |
    +---------------------------+-----------------------------------------------------------+
    | Documentation             | ``https://rgconf.rgoswami.me/``                           |
    +---------------------------+-----------------------------------------------------------+
    | Rust crates               | ``rgconf``, ``rgconf-cli``, ``rgconf-c-abi`` on crates.io |
    +---------------------------+-----------------------------------------------------------+
    | Python package            | ``rgconf`` on PyPI                                        |
    +---------------------------+-----------------------------------------------------------+
    | Research software catalog | ``https://research.rgoswami.me/software/``                |
    +---------------------------+-----------------------------------------------------------+

Runtime registry
----------------

Method-aware citations are declared in ``citations.toml`` at the repository
root. The Rust CLI and the Python package both load that registry. Every
resolution records ``rgconf_software``. ``explain`` and ``--provenance-out``
also record ``rfc9162_ct`` (RFC 9162). Repeated use of the same key is
stored once.

Print BibTeX for the recorded works:

.. code:: sh

    rgconf cite --bibtex

List the same works:

.. code:: sh

    rgconf cite --list

The CLI writes a short citation notice to stderr after a successful run
and leaves stdout unchanged. Hide that notice with ``--no-cite``, or with
``RGCONF_NO_CITE=1``, ``RG_NO_CITE=1``, or ``NO_CITE=1``.

From Python, ``rgconf.cite``, ``rgconf.get_citations``, and
``rgconf.write_bibtex`` expose the same registry. ``RGCONF_NO_CITE=1``
suppresses the process-exit notice.

References for an eOn calculation
----------------------------------

The registry above covers the configuration and its provenance. For a
saddle search, also cite the method that moved the atoms. Match the
estimator in the resolved settings to the paper in the
`eOn bibliography <https://ookcite.turtletech.us/shared/vHUlEf95XzN2>`_.
The `ethane example <https://chemparseplot.rgoswami.me/tutorials/eon/saddle.html>`_
shows how a saved configuration and its trajectory go together.

.. raw:: html

   <iframe class="method-references" loading="lazy" title="Search eOn methods and export BibTeX"
     src="https://ookcite-api.turtletech.us/api/v1/shared/vHUlEf95XzN2/embed?theme=auto&amp;group=year&amp;search=true&amp;bibtex=true&amp;export=true"></iframe>
