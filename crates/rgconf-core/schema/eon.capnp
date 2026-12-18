# Copyright 2023--present rgconf developers
# eOn host/server companion schema.
#
# Shared physics and solver knobs live on RgConf (band, optimizer, minmode,
# dynamics, rate, potential, surrogate, convergence). This companion holds
# eOn-specific server, communicator, directory-layout, and legacy wrapper
# sections so eOn can retire its duplicate schema and handwritten config tables
# without polluting core physics structs.

@0x9e0a4c71d28f5b31;

using Common = import "common.capnp";

struct EonPathsConfig {
  mainDirectory @0 :Text = "." $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Paths", key = "main_directory")]
  );
  states @1 :Text = "states" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Paths", key = "states")]
  );
  bhMinima @2 :Text = "bh_minima" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Paths", key = "bh_minima")]
  );
  kdb @3 :Text = "kdb" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Paths", key = "kdb")]
  );
  kdbScratch @4 :Text = "kdb_scratch" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Paths", key = "kdb_scratch")]
  );
  results @5 :Text = "results" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Paths", key = "results")]
  );
  potentialFiles @6 :Text = "potfiles" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Paths", key = "potential_files")]
  );
  superbasins @7 :Text = "superbasins" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Paths", key = "superbasins")]
  );
  basinHopping @8 :Text = "basin_hopping" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Paths", key = "basin_hopping")]
  );
  saddleSearches @9 :Text = "saddle_searches" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Paths", key = "saddle_searches")]
  );
  minima @10 :Text = "minima" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Paths", key = "minima")]
  );
}

struct EonCommunicatorConfig {
  kind @0 :Text = "local" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Communicator", key = "type")]
  );
  clientPath @1 :Text = "eonclient" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Communicator", key = "client_path")]
  );
  numberOfCpus @2 :UInt32 = 1 $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Communicator", key = "number_of_CPUs")]
  );
  numJobs @3 :UInt32 = 1 $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Communicator", key = "num_jobs")]
  );
  jobsPerBundle @4 :UInt32 = 1 $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Communicator", key = "jobs_per_bundle")]
  );
  scriptPath @5 :Text = "" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Communicator", key = "script_path")]
  );
  maxJobs @6 :UInt32 = 0 $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Communicator", key = "max_jobs")]
  );
  mpiExec @7 :Text = "" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Communicator", key = "mpi_exec")]
  );
}

struct EonDistributedReplicaConfig {
  communicationInterval @0 :Float64 = 1.0 $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Distributed Replica", key = "replica_communication_interval")]
  );
  communicationPort @1 :UInt16 = 0 $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Distributed Replica", key = "replica_communication_port")]
  );
  communicationHost @2 :Text = "localhost" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Distributed Replica", key = "replica_communication_host")]
  );
}

struct EonAmsConfig {
  engine @0 :Text = "" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "AMS", key = "engine")]
  );
  resources @1 :Text = "" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "AMS", key = "resources")]
  );
  xc @2 :Text = "" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "AMS", key = "xc")]
  );
  basis @3 :Text = "" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "AMS", key = "basis")]
  );
  model @4 :Text = "" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "AMS", key = "model")]
  );
  forcefield @5 :Text = "" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "AMS", key = "forcefield")]
  );
  amsHome @6 :Text = "" $Common.mutability(restartOnly) $Common.meta(
    aliases = [
      (format = "ini", section = "AMS_ENV", key = "ams_home"),
      (format = "ini", section = "AMS_ENV", key = "amshome")
    ]
  );
  scmLicense @7 :Text = "" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "AMS_ENV", key = "scm_license")]
  );
  scmTmpdir @8 :Text = "" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "AMS_ENV", key = "scm_tmpdir")]
  );
  engineInput @9 :Text = "" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "AMS_IO", key = "engine_input")]
  );
}

struct EonAseCalculatorsConfig {
  module @0 :Text = "" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "ASE_POT", key = "module")]
  );
  calculator @1 :Text = "" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "ASE_POT", key = "calculator")]
  );
  args @2 :Text = "" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "ASE_POT", key = "args")]
  );
  kwargs @3 :Text = "" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "ASE_POT", key = "kwargs")]
  );
  nwchemBasis @4 :Text = "" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "ASE_NWCHEM", key = "basis")]
  );
  nwchemXc @5 :Text = "" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "ASE_NWCHEM", key = "xc")]
  );
  nwchemCharge @6 :Int32 = 0 $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "ASE_NWCHEM", key = "charge")]
  );
  nwchemMult @7 :Int32 = 1 $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "ASE_NWCHEM", key = "mult")]
  );
  orcaSimpleInput @8 :Text = "" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "ASE_ORCA", key = "simpleinput")]
  );
  orcaBlocks @9 :Text = "" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "ASE_ORCA", key = "blocks")]
  );
  orcaNcores @10 :UInt32 = 1 $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "ASE_ORCA", key = "ncores")]
  );
}

struct EonSocketNwchemConfig {
  host @0 :Text = "localhost" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "SocketNWChemPot", key = "host")]
  );
  port @1 :UInt16 = 9999 $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "SocketNWChemPot", key = "port")]
  );
  unixSocket @2 :Text = "" $Common.mutability(restartOnly) $Common.meta(
    aliases = [
      (format = "ini", section = "SocketNWChemPot", key = "unix_socket"),
      (format = "ini", section = "SocketNWChemPot", key = "unix_socket_path")
    ]
  );
  nwchemSettings @3 :Text = "" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "SocketNWChemPot", key = "nwchem_settings")]
  );
  memInGb @4 :Float64 = 0.0 $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "SocketNWChemPot", key = "mem_in_gb")]
  );
  unixSocketMode @5 :Bool = false $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "SocketNWChemPot", key = "unix_socket_mode")]
  );
  makeUnixSocket @6 :Bool = false $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "SocketNWChemPot", key = "make_unix_socket")]
  );
}

struct EonMpiLayoutConfig {
  ranksPerImage @0 :Int32 = 0 $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "RgpotPot", key = "ranks_per_image")]
  );
}

struct EonLegacyConfig {
  paths @0 :EonPathsConfig;
  communicator @1 :EonCommunicatorConfig;
  distributedReplica @2 :EonDistributedReplicaConfig;
  ams @3 :EonAmsConfig;
  ase @4 :EonAseCalculatorsConfig;
  socketNwchem @5 :EonSocketNwchemConfig;
  mpiLayout @6 :EonMpiLayoutConfig;
}

struct EonLegacyPatch {
  pathsMainDirectory @0 :Common.OptText;
  communicatorKind @1 :Common.OptText;
  communicatorClientPath @2 :Common.OptText;
  ranksPerImage @3 :Common.OptInt32;
}
