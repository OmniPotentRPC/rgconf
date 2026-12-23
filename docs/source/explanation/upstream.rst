==============================
Upstream gaps and design notes
==============================


``rgconf`` keeps its cryptographic and wire boundaries explicit rather than
hiding missing upstream features behind ad-hoc shims.

What rfc9162 does not have yet
------------------------------

The constant ``rgconf::UPSTREAM_PATCHES`` lists what ``rgconf`` needs from
``stackhands/rfc9162`` and release 0.14.4 does not have. A call that needs one of
these returns ``Error::UpstreamPatch`` with the text of the list:

.. table::

    +-----------------------------------------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | Upstream symbol                         | Missing capability                                                                                                                                                                                               |
    +=========================================+==================================================================================================================================================================================================================+
    | ``rfc9162_log::Store::open_concurrent`` | ``Store`` takes the writer lock of a log when it opens and gives it up when it is dropped, so one process at a time can append. ``SharedAppend::append_shared`` waits for a way to take the lock for one append. |
    +-----------------------------------------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``rfc9162-c-abi`` and ``rfc9162-py``    | C and Python bindings for the transparency log belong in the ``rfc9162`` repository rather than duplicating a second copy inside ``rgconf``.                                                                     |
    +-----------------------------------------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+

What rgconf does on top of rfc9162
----------------------------------

RFC 9162 hashes the bytes of an entry and leaves open what they mean. What an
entry of ``rgconf`` means is decided in ``rgconf``:

- **Canonical form of a message**: one Cap'n Proto message can have many byte
  strings. ``rgconf::canonical`` gives the one that the encoding specification of
  Cap'n Proto picks, and ``ProvenanceLog::append_message`` logs it
  (``CanonicalLeaf``). The tests compare the bytes with
  ``capnp convert binary:canonical``.

- **Records of any length**: an entry has at most 65,535 bytes. ``ProvenanceLog``
  stores a longer record under its SHA-256 next to the log. The entry then has
  the hash, the length, the kind and the key of the record (``BlobAppend``), and
  ``ProvenanceLog::record`` checks the record against it.

- **Archive of a run**: ``rgconf::archive`` keeps the log of a run on the disk and
  signs it. See :doc:`/howto/archive-a-run`.

Schema design notes
-------------------

- **Layer vs status separation**: ``ConfigLayer`` ordinals stop at
  ``liveRuntimeEdit`` (@7). ``derivedFromUnset`` is a ``ValueStatus``, not a layer.
  Any legacy parameter map note that calls a fallback or derived rule a layer
  reflects the pre-schema design text rather than the schema.

- **Legacy presence fields** on ``OciNebRefinePatch``: ``OciNebRefinePatch`` retains
  ``hasMaxSteps``, ``hasMaxPhases``, and ``hasMaxInnerIterations`` beside its counts
  to preserve wire ordinals established before ``Opt*`` unions were standardized
  across the rest of the schema.

- **Derived literals vs formulas**: the schema file carries numeric literals
  ``0.5`` on ``band.zoom.triggerForceEvPerAngstrom`` and ``0.972`` on
  ``band.spring.ewKMinEvPerAngstrom2``. When the user leaves those fields unset,
  the resolver computes ``10 * forceTolerance`` and ``0.1 * springConstant``
  instead of returning the raw schema literals.

- **Deprecated gpridge aliases**: ``ci_stability_count`` and ``use_prune`` live in
  ``GpridgeDeprecated`` so older gpridge job files load with
  ``ValueStatus::DeprecatedAlias`` instead of failing parsing.

- **Namespaced extensions**: ``RgConf.extensions`` (@39) and
  ``RgConfPatch.extensions`` (@24) store ``ext.<namespace>.<name>`` entries that
  no compiled companion schema declares.
