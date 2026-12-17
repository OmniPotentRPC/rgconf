==============================
Upstream gaps and design notes
==============================


``rgconf`` keeps its cryptographic and wire boundaries explicit rather than
hiding missing upstream features behind ad-hoc shims.

Upstream rfc9162 v0.11.0 patch list
-----------------------------------

The constant ``rgconf::UPSTREAM_PATCHES`` tracks four operations that belong in
``stackhands/rfc9162`` v0.11.0. Calling the corresponding trait stubs
(``CanonicalLeaf``, ``BlobAppend`` for payloads exceeding ``MAX_ENTRY_LEN`` = 65,535
bytes, and ``SharedAppend``) returns ``Error::UpstreamPatch`` with the exact
upstream requirement:

.. table::

    +---------------------------------------------+-------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | Upstream symbol                             | Missing capability                                                                                                                                                                                                |
    +=============================================+===================================================================================================================================================================================================================+
    | ``rfc9162::canonicalize_capnp``             | ``leaf_hash`` hashes raw bytes without canonicalizing Cap'n Proto messages. Upstream should pack segments, land pointers, and drop trailing zeroes before hashing.                                                |
    +---------------------------------------------+-------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``rfc9162_log::Store::put_blob_and_append`` | ``append`` refuses entries longer than 65,535 bytes. Upstream should store large payloads as blobs and append a short pointer leaf returning its index (``Sidecar::put`` writes a file without appending a leaf). |
    +---------------------------------------------+-------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``rfc9162_tiles::Writer::append_shared``    | ``Writer`` holds ``treeState.lock`` from open until drop. Upstream should provide an append path that releases the lock across idle time so concurrent tasks can append cleanly.                                  |
    +---------------------------------------------+-------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``rfc9162-c-abi`` and ``rfc9162-py``        | C and Python bindings for the transparency log belong in the ``rfc9162`` repository rather than duplicating a second copy inside ``rgconf``.                                                                      |
    +---------------------------------------------+-------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+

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
