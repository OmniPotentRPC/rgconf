# Copyright 2023--present rgconf developers
@0xd782940f9a21b309;

using Common = import "common.capnp";

# Provenance, 8-level input precedence attribution, RFC 9162 Merkle log integration
# (via stackhands/rfc9162, rfc9162-tiles, and rfc9162-log), append-only mid-run
# ParamEdit leaves, live RuntimeControl RPC interface, Software Bill of
# Materials (SBOM), and fat hydrated reproducibility archive schema.
#
# All hashing, inclusion proofs, consistency proofs, C2SP tlog-tiles storage,
# sorted index runs, and Ed25519 signed checkpoints are delegated to
# stackhands/rfc9162 (0.14); rgconf defines zero custom hash chains.

# Strict input precedence order (lowest = 0 to highest = 7).
# Derived values and C ABI struct defaults are NOT precedence layers above CLI;
# they apply only while a field is still unset and are recorded via ValueStatus.
enum ConfigLayer {
  schemaDefault @0;         # Literal wire default in .capnp
  compatibilityProfile @1;  # Named CompatibilityProfile (e.g. eonLegacyIni, gpridgePaper)
  userGlobalToml @2;        # $XDG_CONFIG_HOME/rgpkgs/config.toml
  projectToml @3;           # rgpkgs.toml / .rgpkgs.toml in project tree
  jobConfigFile @4;         # config.ini, job.toml, config.json, or RGCONF_CONFIG
  environmentVar @5;        # RGCONF_* / RGPKGS_* environment variables
  cliFlag @6;               # Explicit CLI flags (--set, --converged-force, --lock, --sbom)
  liveRuntimeEdit @7;       # Mid-run parameter edit via Python API, RuntimeControl RPC, hook, or restart
}

enum ValueStatus {
  defaultValue @0;            # Never set by user; retains literal wire default
  profileDefault @1;          # Unset by user; filled from active CompatibilityProfile
  derivedFromUnset @2;        # Unset by user; derived from another resolved field (never overrides explicit CLI/file/env)
  cAbiFallbackFromUnset @3;   # Unset by user; filled from a C ABI struct initializer
  explicitlySet @4;           # Set in one input layer with no higher-layer override
  layeredOverride @5;         # Set in multiple input layers; highest ConfigLayer won
  mutatedMidRun @6;           # Modified after initial resolution during execution (see HydratedRunArchive.editLog)
  silentlyBypassed @7;        # Explicitly set by user on an inactive backend/method (rejected in strict mode; logged in audit mode)
  deprecatedAlias @8;         # Populated via a deprecated legacy alias
}

# Mirrors `rfc9162_tiles::Checkpoint`: what a log publishes about itself.
struct Rfc9162Head {
  origin @0 :Text;         # Schema-less C2SP checkpoint origin, e.g. "rgconf.omnipotent.rpc/run/<uuid>"
  size @1 :UInt64 = 0;     # Number of leaves covered by the Merkle root
  root @2 :Data;           # 32-byte RFC 9162 Merkle root (`rfc9162::root`)
  rootHex @3 :Text;        # 64-char lowercase hex root (`rfc9162::hex(&root)`)
}

# Mirrors `rfc9162_log::Inclusion` and `rfc9162_log::Located`.
# Verified via `rfc9162::verify_inclusion(&leafHash, index, treeSize, &path, &rootHex)`.
struct Rfc9162InclusionProof {
  index @0 :UInt64 = 0;             # Log leaf index (`Inclusion.index`)
  treeSize @1 :UInt64 = 0;          # Tree size the path proves against (`Inclusion.tree_size`)
  leafHash @2 :Data;                # 32-byte `SHA-256(0x00 || entry)` over the logged bytes (`rfc9162::leaf_hash`)
  path @3 :List(Data);              # Sibling 32-byte subtree roots, innermost first (`Inclusion.path`)
  runManifestIndex @4 :Common.OptUInt64; # Log index of the sealed `RunManifest` (`Located.run.index`)
  runManifestPath @5 :List(Data);   # Inclusion path of the `RunManifest` (`Located.run.path`)
}

# Mirrors `rfc9162::consistency_proof` and `rfc9162_log::Recovery`.
# Verified via `rfc9162::verify_consistency(oldSize, &oldRootHex, newSize, &newRootHex, &path)`.
struct Rfc9162ConsistencyProof {
  oldSize @0 :UInt64 = 0;
  oldRootHex @1 :Text;
  newSize @2 :UInt64 = 0;
  newRootHex @3 :Text;
  path @4 :List(Data); # 32-byte RFC 9162 section 2.1.4 subproof nodes
}

# Mirrors `rfc9162_tiles::Note` and `rfc9162_tiles::Checkpoint`.
# Verified via `rfc9162_tiles::checkpoint::verify(&note, &trusted)` and
# `rfc9162_tiles::checkpoint::verify_cosignatures(&note, &witnesses)`. `head` repeats what the
# note signs, so a reader that trusts it without the note trusts nothing that was signed.
struct Rfc9162CheckpointNote {
  head @0 :Rfc9162Head;
  noteText @1 :Text;               # Full C2SP signed-note text (`Note::to_text()`)
  verifierKeyLines @2 :List(Text); # `<name>+<8 hex key_id>+<base64(type || pubkey)>` (`Verifier::to_text()`)
  witnessKeyLines @3 :List(Text);  # Optional witness cosigner verifier lines (`ED25519_COSIGNATURE = 0x04`)
}

struct ParamValue {
  union {
    unset @0 :Void;
    boolVal @1 :Bool;
    int64Val @2 :Int64;
    uint64Val @3 :UInt64;
    float64Val @4 :Float64;
    textVal @5 :Text;
    intList @6 :List(Int64);
    floatList @7 :List(Float64);
    textList @8 :List(Text);
  }
}

struct LayerAssignment {
  layer @0 :ConfigLayer;
  sourceOrigin @1 :Text; # e.g. "config.ini:42", "rgpkgs.toml:18", "ENV:RGPKGS_LOCK", "CLI:--converged-force"
  rawValue @2 :ParamValue;
}

struct ResolvedParam {
  canonicalKey @0 :Text;
  component @1 :Text;
  legacySection @2 :Text;
  legacyKey @3 :Text;
  value @4 :ParamValue;
  defaultValue @5 :ParamValue;
  dimension @6 :Common.DimensionKind = dimensionless;
  unit @7 :Common.CanonicalUnit = none;
  unitSymbol @8 :Text;
  mutability @9 :Common.MutabilityTier = mutableLive;
  status @10 :ValueStatus = defaultValue;
  winningLayer @11 :ConfigLayer = schemaDefault;
  winningOrigin @12 :Text = "schema";
  layerHistory @13 :List(LayerAssignment);
  bypassWarning @14 :Text = "";
}

# Origin of a mid-run parameter edit recorded as a leaf in the run's rfc9162 log.
enum EditOrigin {
  userPythonApi @0;           # Python solver.set(...) / calc.set(...) / band.apply_patch(...)
  userRpcControl @1;          # Cap'n Proto RuntimeControl.applyPatch over the run's Unix socket
  betweenStepHook @2;         # Registered between-step callback hook
  checkpointRestart @3;       # Restart from checkpoint with edited config.toml / RgConfPatch
  internalRefineHandoff @4;   # OptimizerHandoffConfig switching primary -> secondary method at forceThreshold
  internalClimbingImageArm @5;# ClimbingImageConfig arming climbing image when force < triggerForce
  internalZoomRedistribute @6;# ZoomNebConfig redistributing band images onto window around peak
  internalOciNebEnter @7;     # OciNebRefineConfig entering inline or post-band min-mode phase
  internalOciNebExit @8;      # OciNebRefineConfig exiting min-mode phase
  internalSaddlePushOff @9;   # SaddleIndexCheckConfig pushing off higher-order saddle (index > expectedIndex)
  internalTrustRadiusAdapt @10;# Trust-region controller adapting trust radius
  userLibraryCall @11;        # rgconf::apply_edit or rgconf_apply_edit called by the running program
}

# Deterministic state-transition actions executed by a component when a parameter changes mid-run.
enum StateTransitionAction {
  none @0;
  resetLbfgsHistory @1;          # Clears secant pairs (s_k, y_k) and resets H_0 scale
  rebuildPreconditioner @2;      # Rebuilds Packwood Exp / sparse Cholesky preconditioner at current geometry
  recomputeClimbingImage @3;     # Re-evaluates interior image energies and updates ci_index / tangents
  redistributeBandImages @4;     # Interpolates band onto zoomed window and clears optimizer + endpoint cache
  clearEndpointEnergyCache @5;   # Invalidates cached endpoint energies [E_0, E_{N-1}]
  reinitializeThermostatRng @6;  # Rescales velocities / re-seeds thermostat Ornstein-Uhlenbeck state
  reopenPotentialSession @7;     # Reconfigures or reopens underlying rgpot/cpmdc/nwchemc/lammpc session
  reseedDimerRotation @8;        # Clears rotational CG search direction and resets trial angle state
  clearForceCache @9;            # Drops the energies and forces kept for the current geometry
}

# Append-only event record for every mid-run parameter change (external or internal handoff).
# Each ParamEdit is a leaf of the run's `rfc9162_log::Store`: the message in its canonical
# form, without `inclusionProof`, which exists only once the leaf is in the log. In an archive
# and in the answer to a call the proof is there, against the signed checkpoint next to it.
# A value that follows from an edited one by a formula gets a record of its own, whose
# `derivedFrom` says what it follows from. The records replayed in order over the parameters
# at the start therefore give the parameters at the end.
# A post-transition state vector is a content-addressed blob `blob/<hex>` in the `PackStore`.
struct ParamEdit {
  editSeq @0 :UInt64;                     # Number of the record in the run, from 0
  outerIteration @1 :UInt64;
  innerStep @2 :UInt64;
  forceEvalCount @3 :UInt64;
  wallTimeNanoseconds @4 :UInt64;         # Time since the archive of the run was begun, by a clock that is never set back
  canonicalKey @5 :Text;
  component @6 :Text;                     # First name of the canonical key
  oldValue @7 :ParamValue;
  newValue @8 :ParamValue;
  unit @9 :Common.CanonicalUnit = none;
  mutabilityTier @10 :Common.MutabilityTier = mutableLive;
  origin @11 :EditOrigin;
  actorOrHookName @12 :Text;              # Who asked for the change, or the hook that made it
  reason @13 :Text;
  stateActionsTaken @14 :List(StateTransitionAction); # What the program did before its next step, for the change as a whole
  stateBlobHex @15 :Text;                 # Lowercase hex SHA-256 of the post-transition state vector, at `blob/<hex>` in the PackStore
  inclusionProof @16 :Rfc9162InclusionProof; # Inclusion proof of this ParamEdit leaf in the run's rfc9162 log
  derivedFrom @17 :Text;                  # Where a value comes from that was not assigned: it follows from an assigned one, such as "derived:optimizer.maxAtomMoveAngstrom", or the parameter was unset. Empty for an assigned value
}

enum PackageEcosystem {
  pypi @0;
  cargo @1;
  mesonWrap @2;
  cmakeFetch @3;
  genericNative @4;
  condaPixi @5;
  systemLibrary @6;
  pythonEditable @7;
}

struct HashDigest {
  algorithm @0 :Text = "SHA-256";
  hexDigest @1 :Text;
}

struct ComponentSbomRecord {
  name @0 :Text;
  version @1 :Text;
  purl @2 :Text;
  bomRef @3 :Text;
  ecosystem @4 :PackageEcosystem = genericNative;
  vcsUrl @5 :Text = "";
  gitCommitSha @6 :Text = "";
  gitBranchOrTag @7 :Text = "";
  gitTreeDirty @8 :Bool = false;
  gitDiffBlobHex @9 :Text = ""; # Lowercase hex SHA-256 of the diff, at `blob/<hex>` in the PackStore, if gitTreeDirty is true
  appliedPatches @10 :List(Text);
  compileFlags @11 :List(Text);
  featureGates @12 :List(Text);
  abiMajor @13 :UInt16 = 0;
  abiMinor @14 :UInt16 = 0;
  hashes @15 :List(HashDigest);
}

enum ArtifactRole {
  potentialModel @0;
  pseudopotential @1;
  forceFieldFile @2;
  reactantStructure @3;
  productStructure @4;
  initialPathFrame @5;
  displacementVector @6;
  gleMatrixA @7;
  gleMatrixC @8;
  inputLockFile @9;
  rawUserConfig @10;
  checkpointState @11;
}

enum CompressionCodec {
  none @0;
  zstd @1;
  gzip @2;
  xz @3;
  deflatePackStore @4; # Stored in `rfc9162_tiles::PackStore` (`blob/<hex>`, DEFLATE-compressed per record)
}

struct InlineBlob {
  codec @0 :CompressionCodec = deflatePackStore;
  uncompressedSizeBytes @1 :UInt64 = 0;
  blobHex @2 :Text;        # Lowercase hex SHA-256; the bytes are at `blob/<hex>` in `repro/.sidecar/pack`
  compressedBytes @3 :Data;# Populated only when exporting a standalone single-message wire stream
}

struct ExternalBlob {
  archiveRelPath @0 :Text; # e.g. "artifacts/sha256/e3b0c442..."
  originalPath @1 :Text;
}

# Each ArtifactRecord is a leaf of the run's `rfc9162_log::Store`: the message in its canonical
# form without `inclusionProof`, which holds the proof of that leaf in an archive.
struct ArtifactRecord {
  role @0 :ArtifactRole;
  logicalName @1 :Text;
  sizeBytes @2 :UInt64 = 0;
  blobHex @3 :Text;        # Lowercase hex SHA-256 of artifact bytes (`rfc9162::hex`)
  mediaType @4 :Text = "application/octet-stream";
  lengthUnit @5 :Common.CanonicalUnit = angstrom;
  energyUnit @6 :Common.CanonicalUnit = ev;
  inclusionProof @7 :Rfc9162InclusionProof;
  union {
    inline @8 :InlineBlob;
    external @9 :ExternalBlob;
  }
}

enum LockFormatKind {
  cyclonedxJson @0;
  pep751PylockToml @1;
  uvLockToml @2;
  pixiLockYaml @3;
  cargoLockToml @4;
}

struct PackagePinOverride {
  packageName @0 :Text;
  lockVersion @1 :Text;
  overrideVersion @2 :Text;
  sourceLayer @3 :ConfigLayer;
  sourceOrigin @4 :Text;
}

struct LockInputRecord {
  format @0 :LockFormatKind;
  resolvedLayer @1 :ConfigLayer;
  path @2 :Text;
  blobHex @3 :Text;
  rawContent @4 :Text;
  pinOverrides @5 :List(PackagePinOverride);
}

enum RuntimeVerifyMode {
  strictEnforceAll @0;
  warnOnDrift @1;
  auditOnly @2;
}

struct SbomManifest {
  cyclonedxSpecVersion @0 :Text = "1.5";
  bomSerialNumberUrn @1 :Text;
  timestampIso8601 @2 :Text;
  verifyMode @3 :RuntimeVerifyMode = strictEnforceAll;
  inlineArtifactThresholdBytes @4 :UInt64 = 67108864; # 64 MiB default threshold
  components @5 :List(ComponentSbomRecord);
  artifacts @6 :List(ArtifactRecord);
  lockInputs @7 :List(LockInputRecord);
  # Signed checkpoints of the logs of toolchains, datasets or other runs that this run used.
  includedChildCheckpoints @8 :List(Rfc9162CheckpointNote);
  cyclonedxJson @9 :Text;
  hostKernel @10 :Text;
  hostCpuArch @11 :Text;
  cpuModelName @12 :Text;
  mpiLibraryVersion @13 :Text;
  blasLapackBackend @14 :Text;
  gpuRuntimeVersion @15 :Text;
  inclusionProof @16 :Rfc9162InclusionProof; # Proof of the SbomManifest leaf in the run's rfc9162 log
}

struct EnvVarRecord {
  name @0 :Text;
  value @1 :Text;
  consumedByLayer @2 :Bool = true;
  redacted @3 :Bool = false;
}

# Authenticated reproducibility archive of one run, backed by `stackhands/rfc9162`.
#
# The archive is a directory. This message is in `repro/archive.bin` (standard stream framing,
# one canonical segment). The run's log and its blobs are in the pack file that
# `sidecarPackRelPath` names. An artifact longer than `sbom.inlineArtifactThresholdBytes` is a
# file under `artifacts/sha256/<hex>`.
#
# The leaves of the log, in order. Each is a canonical message behind its kind, key and type id:
#   - Leaf 0 (`run`, the UUID of the run): this message as it is when the run starts, which is
#     every field except `sbom`, `editLog`, `initCheckpointNote`, `finalCheckpointNote` and the
#     proofs. Proven by `resolvedConfigProof`.
#   - Leaf 1 (`sbom`, the UUID of the run): `sbom` without `artifacts` and `inclusionProof`,
#     proven by `sbom.inclusionProof`.
#   - Leaves 2..2+A-1 (`artifact`, the logical name): each `ArtifactRecord` in `sbom.artifacts`
#     that the run starts with, proven by `artifact.inclusionProof`.
#   - Leaf 2+A: initial `RunManifest` sealed by `Store::seal()` (`initCheckpointNote` signs size `2+A+1`).
#   - For each accepted change of parameters: its `ParamEdit` records in `editLog` (`edit`, the
#     canonical key), proven by `edit.inclusionProof`, then the `RunManifest` that seals them,
#     because a change is answered with a signed checkpoint.
#   - For each `RuntimeControl.checkpointNow`: what the program restarts from, as further records
#     of `sbom.artifacts` with the role `checkpointState`, then their `RunManifest`.
#   - `finalCheckpointNote` signs the log when the archive is written: at the end of the run, or
#     at a `RuntimeControl.checkpointNow`. All inclusion proofs are against this tree.
#   - `initToFinalConsistency` (`Rfc9162ConsistencyProof`) proves via `rfc9162::verify_consistency`
#     that the tree at `finalCheckpointNote` only appended to the tree at `initCheckpointNote`.
# `resolvedParams` has the parameters at the start of the run; `editLog` has what changed. The
# value of a secret is the text `redacted` in both.
struct HydratedRunArchive {
  archiveVersion @0 :UInt16 = 1;
  runUuid @1 :Text;
  parentCheckpointNote @2 :Rfc9162CheckpointNote; # Populated when resumed from a prior run's checkpoint
  hasParentCheckpoint @3 :Bool = false;
  createdAtIso8601 @4 :Text;
  activeProfile @5 :Common.CompatibilityProfile = rgconfCanonical;
  sidecarPackRelPath @6 :Text = "repro/.sidecar/pack"; # `rfc9162_tiles::PackStore` file path
  initCheckpointNote @7 :Rfc9162CheckpointNote;        # Signed C2SP checkpoint before first force evaluation
  finalCheckpointNote @8 :Rfc9162CheckpointNote;       # Latest signed C2SP checkpoint covering all edits
  initToFinalConsistency @9 :Rfc9162ConsistencyProof;  # Proves edit history only appended to initCheckpointNote
  resolvedConfigProof @10 :Rfc9162InclusionProof;      # Inclusion proof of the resolved-config leaf (index 0)
  resolvedParams @11 :List(ResolvedParam);
  sbom @12 :SbomManifest;
  overriddenCanonicalKeys @13 :List(Text); # Parameters that a user gave a value when the run started
  bypassedCanonicalKeys @14 :List(Text);   # Those of them that belong to a union member that is not selected
  editLog @15 :List(ParamEdit);
  configFileChain @16 :List(Text);
  redactedCliArgv @17 :List(Text);
  environmentVars @18 :List(EnvVarRecord);
}

# What a user can ask of a program while it runs. A program in Rust serves this with
# `rgconf::steer::Steering`. `rgconf::steer::Client` and the command `rgconf steer` call it.
#
# The run serves it on a Unix socket (`ServeConfig.controlUnixSocket`) that belongs to the user
# who started the run. A connection of any other user is closed before a request is read. There
# is no TCP form, because over TCP the interface could not tell who calls.
#
# A call that has no answer yet when it is cancelled, or when its connection ends, is dropped:
# unless the run has begun with it, nothing of it happens.
interface RuntimeControl {
  # Return current iteration counters, current signed C2SP checkpoint note, and serialized RgConf.
  # The values are those of the last step boundary. `rgconfBytes` is a message in the standard
  # stream framing; a parameter at its schema default is not written. `otherParams` has the
  # parameters that are set but have no place in RgConf: those of the companion schemas, and the
  # fields of union members that are not selected.
  getSnapshot @0 () -> (
    outerIteration :UInt64,
    innerStep :UInt64,
    forceEvalCount :UInt64,
    checkpointNote :Rfc9162CheckpointNote,
    rgconfBytes :Data,
    paused :Bool,
    otherParams :List(ResolvedParam)
  );

  # Apply a presence-aware RgConfPatch at the next step boundary (or at applyAtIteration if > current),
  # append each resulting ParamEdit leaf to the run's rfc9162_log::Store, seal and sign a new
  # C2SP checkpoint note, and return the applied ParamEdit records (with inclusion proofs) plus
  # the consistency proof from the previous checkpoint head. `patchBytes` is an RgConfPatch in the
  # standard stream framing. A patch is applied as a whole or not at all. When it is refused,
  # `accepted` is false, `message` has the diagnostic that the same value gets in a configuration
  # file, and neither the run nor its log changes. A patch for a later iteration is checked when
  # it comes, and again when its iteration has come, because other changes can lie in between.
  applyPatch @1 (patchBytes :Data, reason :Text, actor :Text, applyAtIteration :UInt64) -> (
    accepted :Bool,
    message :Text,
    appliedEdits :List(ParamEdit),
    newCheckpointNote :Rfc9162CheckpointNote,
    consistencyFromPrevious :Rfc9162ConsistencyProof
  );

  # Pause stepping cleanly at the next step boundary so an external controller can inspect state.
  # The answer comes when the run has stopped. The pause belongs to the run: it lasts until
  # `resume`, or as long as the program lets a pause last, also when the connection that asked for
  # it is gone. All other calls work during it.
  pauseAtNextStep @2 () -> (
    pausedIteration :UInt64,
    pausedForceEvalCount :UInt64,
    checkpointNote :Rfc9162CheckpointNote,
    pausedInnerStep :UInt64
  );

  # Resume stepping after pauseAtNextStep. `ok` is false when the run was not paused.
  resume @3 () -> (ok :Bool);

  # Seal the rfc9162_log::Store, write a self-contained checkpoint bundle to path, and return the
  # signed C2SP checkpoint note. The bundle is a HydratedRunArchive directory; what the program
  # restarts from is in it as artifacts of the role `checkpointState`. `path` is absolute and does
  # not exist yet. When the bundle cannot be written, `ok` is false and `message` has the reason.
  checkpointNow @4 (path :Text) -> (ok :Bool, checkpointNote :Rfc9162CheckpointNote, message :Text);
}
