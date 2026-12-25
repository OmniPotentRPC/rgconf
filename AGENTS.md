# Agents

Generated from docs/orgmode by tools/generate_llm_docs.py.

Build with cargo. The workspace crate is `rgconf`. The C ABI is `rgconf-c-abi` and the header is `include/rgconf.h`. Python lives in `python/` (PyO3, module `_core`) and `bind/ext.cpp` (nanobind).

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
emacs --batch -l docs/export.el
python3 tools/generate_llm_docs.py
sphinx-build -b html -W -n docs/source docs/build
```

Public config structs are `#[non_exhaustive]` with `Default` and `with_*` setters. Provenance leaves go through the `rfc9162` crate. Production code does not call `unwrap_or` or `clamp`, and it does not introduce a bare `1e-N` literal. New files carry `Copyright 2023--present rgconf developers`.

# index.org

## rgconf



Every resolved parameter retains its exact origin, source alias, precedence
layer, physical unit, and mutability tier, and can be audited in an RFC 9162
Merkle transparency log.

* Direct answers to common questions

Evaluating =rgconf= for a solver crate, C/C++ engine shim, or legacy INI/TOML
driver? Read :doc:`/explanation/architecture`, or jump straight to a
question:


* Capabilities


* Quickstart


* Documentation map

# tutorials/resolve.org

## Resolve a client file with the CLI


This tutorial walks through resolving an eOn INI file, a gpridge TOML file,
and CLI overrides with the =rgconf= command-line program, then checking the
RFC 9162 inclusion proof and inspecting parameter metadata.

* Install the CLI

Install the 0.8.0 binary from crates.io (or from a local checkout with
=cargo install --locked --path crates/rgconf-cli=):

```bash
cargo install --locked rgconf-cli --version 0.8.0
```

* Write an eOn INI client file

Create =client.ini= with legacy eOn sections:

```ini
[Main]
job = minimization
temperature = 300

[Optimizer]
opt_method = cg
converged_force = 0.03
max_move = 0.2

[Refine]
opt_method = fire
threshold = 0.2

[Nudged Elastic Band]
images = 7
```

=images= counts intermediate images only. The =total_from_intermediate_plus_2=
transform adds the two endpoints, so =7= resolves to =band.imageCount=9=.

* Resolve non-default fields

Run =rgconf resolve= with the =eonLegacyIni= compatibility profile:

```bash
rgconf resolve --profile eonLegacyIni --ini client.ini
```

=rgconf resolve= prints the active profile followed by every parameter whose
status differs from =defaultValue=, showing its resolved value, =ValueStatus=,
and origin:

- =optimizer.convergence.forceToleranceEvPerAngstrom=0.03= is marked
  =explicitlySet= from =client.ini=.
- =band.convergence.forceToleranceEvPerAngstrom=0.03= is marked
  =derivedFromUnset=, because =eonLegacyIni= inherits the optimizer force
  tolerance when no band tolerance is specified.
- =[Refine]= is routed to =optimizer.handoff.*= because =runtime.job= is
  =minimization=. Setting =job = nudged_elastic_band= routes the same section
  to =band.refine.handoff.*=.

Use =rgconf validate= with the same flags when you want the same resolution
and bounds check in CI scripts.

* Resolve a gpridge TOML file

The same binary resolves TOML job files under =gpridgeLegacyToml= or
=gpridgePaper=:

```toml
[run]
max_iterations = 150
output = "neb_out.h5"

[band]
nimages = 8
force_tol = 0.05

[oracle]
potential = "lj"
```

```bash
rgconf resolve --profile gpridgeLegacyToml --toml gpr.toml
```

When a TOML file sets both =[band] max_iterations= and =[run] max_iterations=,
the =gpridgeLegacyToml= profile gives =[run]= precedence over =[band]= rather
than raising a same-layer conflict error.

* Ask for an RFC 9162 inclusion proof

Run =rgconf explain= to emit all 1,803 resolved fields (including untouched
=defaultValue= entries), append them to an in-memory =rfc9162_log::Store=,
and verify the Merkle inclusion proof of the first leaf:

```bash
rgconf explain --profile eonLegacyIni --ini client.ini
```

The final line confirms the cryptographic audit:

```text
provenance leaves 1804 inclusion ok
```

Leaf 0 records the active profile header (=profile eonLegacyIni=), followed
by one leaf per canonical parameter (1,804 leaves = 1 header + 1,803
parameters). The command fails with a non-zero exit
code if =log.root_matches_rfc9162()= or =rfc9162::verify_inclusion= fails.

* Inspect schema metadata with describe

Use =rgconf describe <canonical-key>= to query the compiled catalog for a
field's type, documentation, physical unit, numeric bounds, and CLI flags:

```bash
rgconf describe band.imageCount
rgconf describe lineb.imageHessianStep
```

* Next steps

- Embed the resolver directly in Rust:
  :doc:`/tutorials/getting-started-rust`.
- Call the Python bindings or the C11 ABI 0.2.0:
  :doc:`/tutorials/getting-started-python-c`.
- Walk through fixed-energy tunneling paths:
  :doc:`/tutorials/fixed-energy-lineb`.

# tutorials/getting-started-rust.org

## Getting started with Rust


The =rgconf= crate provides the deterministic 8-layer resolver, CODATA 2018
unit converter, runtime =ParamEdit= mutability hooks, RFC 9162 transparency
log, and optional generated Cap'n Proto wire modules for all 15 bundled
schemas.

* Add rgconf to Cargo.toml

Add =rgconf= without wire codegen if you only need text resolution, catalog
introspection, and provenance:

```toml
[dependencies]
rgconf = "0.8"
```

Enable the =capnp-wire= feature when your crate reads or writes framed binary
Cap'n Proto messages against the bundled schemas (requires =capnp= on =PATH=
at build time):

```toml
[dependencies]
rgconf = { version = "0.8", features = ["capnp-wire"] }
capnp = "0.20"
```

The feature =capnp-wire= also has =rgconf::archive=, the signed archive of a
run. The feature =steer= includes it and adds the socket through which a
program can be steered while it runs, on Unix.

* Resolve layered inputs

Create a =Resolver= with a =Profile=, merge one or more input layers
(=merge_ini=, =merge_toml=, =merge_json=, =merge_env=, =merge_args=), and
call =resolve()=:

```rust
use rgconf::{ConfigLayer, Profile, Resolver};

fn main() -> Result<(), rgconf::Error> {
    let mut resolver = Resolver::new(Profile::EonLegacyIni);

    resolver.merge_ini(
        ConfigLayer::JobConfigFile,
        "[Optimizer]\nconverged_force = 0.03\n[Nudged Elastic Band]\nimages = 7\n",
        "client.ini",
    )?;
    resolver.merge_env([("RGCONF_BAND_IMAGE_COUNT", "11")])?;

    let resolution = resolver.resolve()?;
    let images = resolution.require("band.imageCount")?;
    assert_eq!(images.value.to_string(), "11");
    assert_eq!(images.status.name(), "layeredOverride");
    assert_eq!(images.layer, ConfigLayer::EnvironmentVar);

    let band_tol = resolution.require("band.convergence.forceToleranceEvPerAngstrom")?;
    assert_eq!(band_tol.value.to_string(), "0.03");
    assert_eq!(band_tol.status.name(), "derivedFromUnset");
    Ok(())
}
```

Each =ResolvedField= carries =value=, =status= (=ValueStatus=), =layer=
(=ConfigLayer=), =origin=, =line=, =via=, =history=, =unit=, =mutability=,
=deprecated=, and =type_name=. Call =resolution.values_json()= for a flat
key-value JSON map or =resolution.detailed_json()= for the full provenance
envelope.

* Apply runtime edits and record RFC 9162 provenance

Live parameter updates go through =apply_edit=. Fields marked =restartOnly=
reject =EditOrigin::LiveCall= and require =EditOrigin::CheckpointRestart=.
Fields marked =betweenStepsWithHook= return deterministic =EditAction= hooks
for the solver loop to execute between iterations:

```rust
use rgconf::{
    apply_edit, ConfigLayer, EditAction, EditOrigin, ParamValue, Profile, ProvenanceLog, Resolver,
};

fn update_and_audit() -> Result<(), rgconf::Error> {
    let mut resolver = Resolver::new(Profile::RgconfCanonical);
    resolver.merge_toml(
        ConfigLayer::JobConfigFile,
        "[band]\nnimages = 7\n",
        "job.toml",
    )?;
    let mut resolution = resolver.resolve()?;

    // Live edit on a betweenStepsWithHook key returns transition hooks.
    let edit = apply_edit(
        &mut resolution,
        "band.spring.constantEvPerAngstrom2",
        ParamValue::Float(5.0),
        EditOrigin::LiveCall,
    )?;
    assert!(edit.actions.contains(&EditAction::RecomputeClimbingImage));

    // Append initial snapshot and edit record to an RFC 9162 log.
    let mut log = ProvenanceLog::open()?;
    log.append_config(&resolution)?;
    log.append_edit(&edit)?;
    assert!(log.root_matches_rfc9162());
    assert!(log.inclusion_ok(0));
    Ok(())
}
```

=apply_change= changes several parameters together, or none of them, and also
returns those that follow from the new ones by a formula. This log is in
memory; =ProvenanceLog::on= opens one in a directory or a pack file. To keep the
log of a run on the disk and sign it, see :doc:`/howto/archive-a-run`.
To let a user change the parameters from outside, see
:doc:`/howto/steer-a-run`.

* Write one log from several processes

=ProvenanceLog::on= keeps every other writer out until the log is dropped. When
several processes record into one log, each of them opens it with
=ProvenanceLog::shared=. A writer then has the log for one change at a time, and
its records go behind what the others have written:

```rust
use rfc9162_tiles::PackStore;
use rgconf::provenance::{record_bytes, SharedAppend};
use rgconf::ProvenanceLog;
use std::time::Duration;

fn record_start(worker: u32) -> Result<u64, Box<dyn std::error::Error>> {
    let pack = PackStore::open_shared("run.log")?;
    let mut log = ProvenanceLog::shared(pack, Duration::from_secs(60))?;
    let key = format!("worker.{worker}");
    Ok(log.append_shared(&record_bytes("worker", &key, b"started"))?)
}
```

=append_shared= gives the index of the entry in the log of all writers. A
writer that does not get the log within the given time returns an error.
=ProvenanceLog::seal= and =ProvenanceLog::checkpoint= cover the records of every
writer.

- The stores are in the crate =rfc9162-tiles=, and its version has to be the one
  that =rgconf= builds with, 0.15.
- A pack has to be opened with =PackStore::open_shared=. The writers lock the empty
  files =run.log.turn= and =run.log.turn.next= beside it, which stay there. A
  directory is opened with =PosixStore::open=, as for one writer.
- When a writer is killed, the next one on the same machine goes on behind the
  last change that was complete.
- The writers can run on several machines with a common network file system, when
  its locks work; on one that grants a lock to everyone who asks, records get
  lost. The locks of a writer that was killed on another machine stay until
  somebody who knows that it is gone removes them: the one beside a pack with
  =PackStore::break_lock=, and =.state/treeState.lock= in the log with
  =TileStore::delete=.
- Windows and Solaris do not have the lock that this needs. There a shared log in
  files is an error.

* Convert physical units with CODATA 2018 constants

Use =rgconf::convert= and =rgconf::convert_stress= to translate values across
compatible physical dimensions without magic literals:

```rust
use rgconf::{convert, convert_stress, StressSign, Unit};

fn convert_units() -> Result<(), rgconf::Error> {
    let _force_ev_a = convert(
        0.001,
        Unit::HartreePerBohr,
        Unit::EvPerAngstrom,
    )?;
    let _stress_gpa = convert_stress(
        0.01,
        Unit::EvPerAngstrom3,
        StressSign::CauchyPositiveTensile,
        Unit::Gpa,
        StressSign::VirialPositiveCompressive,
    )?;
    Ok(())
}
```

* Decode Cap'n Proto patch overlays (capnp-wire)

With =features = ["capnp-wire"]= enabled, =rgconf= compiles and re-exports all
15 bundled schemas as Rust modules (=rgconf::common_capnp=,
=rgconf::optimizer_capnp=, =rgconf::band_capnp=, =rgconf::descriptor_capnp=,
=rgconf::gpridge_capnp=, =rgconf::eon_capnp=, =rgconf::potential_capnp=,
=rgconf::rate_capnp=, =rgconf::rgconf_capnp=, and siblings).

Solvers like =rgmin= and =rgsaddle= decode =*Patch= structs rather than full
resolved structs so unset fields preserve crate-local defaults:

```rust
#[cfg(feature = "capnp-wire")]
fn overlay_optimizer_patch(
    reader: rgconf::optimizer_capnp::optimizer_patch::Reader<'_>,
    max_move: &mut f64,
) -> capnp::Result<()> {
    use rgconf::common_capnp::opt_float64;

    if reader.has_max_atom_move_angstrom() {
        if let opt_float64::Value(v) = reader.get_max_atom_move_angstrom()?.which()? {
            *max_move = v;
        }
    }
    Ok(())
}
```

See :doc:`/howto/ecosystem-integration` for the full pattern used
across the 13 consolidated repositories, and :doc:`/reference/schemas`
for the complete list of exported wire modules.

# tutorials/getting-started-python-c.org

## Getting started with Python and the C11 ABI


=rgconf= exposes identical resolution semantics across Python (=rgconf._core=
PyO3 extension with automatic =ctypes= fallback to =librgconf_c_abi=), C11
(=include/rgconf.h=, ABI 0.2.0), and Meson subproject builds (including a
Cargo-free =schema_only= mode).

* Python bindings

** Install from PyPI

```bash
python -m pip install "rgconf==0.8.0"
```

When building from a local checkout, run
=maturin develop --manifest-path python/Cargo.toml=.
That installs the native PyO3 =_core= extension beside
=python/rgconf/__init__.py=.
If =_core= is not compiled, the package falls back to =librgconf_c_abi.so=
(searched via =RGCONF_C_ABI=, then =target/debug= and =target/release=). A
nanobind module in =bind/ext.cpp= also wraps the C ABI for C++ Python builds.

** Resolve INI, TOML, JSON, and CLI overlays

```python
from rgconf import (
    abi_version,
    catalog,
    profile_defaults,
    resolve_ini_detailed,
    resolve_ini_fields,
    resolve_json_fields,
    resolve_toml_with_cli,
)

# Check compiled ABI contract (0.2.0 -> 0x000200).
assert abi_version() == ((0 << 16) | (2 << 8) | 0)

# Flat canonical dictionary with native Python scalar/list types.
fields = resolve_ini_fields(
    "eonLegacyIni",
    "[Optimizer]\nconverged_force = 0.03\n[Nudged Elastic Band]\nimages = 7\n",
    "client.ini",
)
assert fields["optimizer.convergence.forceToleranceEvPerAngstrom"] == 0.03
assert fields["band.imageCount"] == 9

# Detailed provenance envelope with status, layer, origin, via, unit, mutability.
detailed = resolve_ini_detailed(
    "eonLegacyIni",
    "[Optimizer]\nconverged_force = 0.03\n",
    "client.ini",
)
entry = detailed["fields"]["band.convergence.forceToleranceEvPerAngstrom"]
assert entry["value"] == 0.03
assert entry["status"] == "derivedFromUnset"

# Layer CLI flags on top of a gpridge TOML file.
toml_doc = '[run]\nmax_iterations = 25\n[oracle]\npotential = "lj"\n'
layered = resolve_toml_with_cli(
    "gpridgeLegacyToml",
    toml_doc,
    ["--max-iterations", "77"],
    "gpr.toml",
)
assert layered["fields"]["band.convergence.maxIterations"]["value"] == 77
assert layered["fields"]["band.convergence.maxIterations"]["layer"] == "cliFlag"

# JSON input and catalog / profile introspection.
from_json = resolve_json_fields(
    "eonLegacyIni",
    '{"Optimizer": {"converged_force": 0.025}}',
    "client.json",
)
assert from_json["optimizer.convergence.forceToleranceEvPerAngstrom"] == 0.025

cat = catalog()
assert cat["paramCount"] == 1803
defaults = profile_defaults("gpridgeLegacyToml")
assert defaults["band.convergence.maxIterations"] == 200
```

* C11 ABI 0.2.0

The public C header is =include/rgconf.h=. Every function that allocates a
returned string writes a NUL-terminated heap buffer to =*out_text=, returns
=0= on success (non-zero on failure with =*out_text = NULL=), and records the
diagnostic in thread-local storage readable via =rgconf_last_error()=. Release
every returned buffer with =rgconf_free()= (=rgconf_free(NULL)= is a safe
no-op).

** Minimal C11 example

```c
#include "rgconf.h"

#include <stdio.h>

int main(void) {
    if (rgconf_abi_version() != RGCONF_ABI_VERSION) {
        fprintf(stderr, "ABI mismatch: runtime=0x%x header=0x%x\n",
                rgconf_abi_version(), RGCONF_ABI_VERSION);
        return 1;
    }

    const char *toml = "[run]\nmax_iterations = 25\n[oracle]\npotential = \"lj\"\n";
    const char *argv[] = {"--max-iterations", "77"};
    char *json_out = NULL;

    if (rgconf_resolve_toml_with_cli_json(
            "gpridgeLegacyToml", toml, "gpr.toml", 2, argv, &json_out) != 0) {
        fprintf(stderr, "rgconf error: %s\n", rgconf_last_error());
        return 1;
    }

    printf("%s\n", json_out);
    rgconf_free(json_out);
    return 0;
}
```

** Build and install with Meson

Build =librgconf_c_abi.so= (or =.dylib= on macOS), install =include/rgconf.h=,
install all 15 =.capnp= schemas to =${datadir}/rgconf/schema=, and emit
=rgconf.pc=:

```bash
meson setup build --buildtype=release --prefix="$HOME/.local"
meson compile -C build
meson test -C build
meson install -C build
```

Link against an installed prefix with =pkg-config=:

```bash
cc -std=c11 app.c $(pkg-config --cflags --libs rgconf) -o app
```

** Use Meson subproject dependencies (full vs schema_only)

C/C++/Fortran repositories consuming =rgconf= as a Meson subproject can choose
between the compiled C ABI and the Cargo-free schema bundle:

```meson
# Full C11 ABI + headers + schema variables (requires Cargo):
rgconf_dep = dependency('rgconf', fallback: ['rgconf', 'rgconf_dep'])

# Schema files only -- skips Cargo and rustc completely:
rgconf_schema = dependency(
  'rgconf-schema',
  fallback: ['rgconf', 'rgconf_schema_dep'],
  default_options: ['schema_only=true'],
)
schema_dir = rgconf_schema.get_variable('schemadir')
potential_capnp = rgconf_schema.get_variable('potential_schema')
common_capnp = rgconf_schema.get_variable('common_schema')
```

C prototypes are declared in =include/rgconf.h=. Python exports are the
=__all__= list in =python/rgconf/__init__.py= (15 callables, including
=cite=, =get_citations=, and =write_bibtex=). Parameter definitions:
:doc:`/reference/parameters`. Multi-repo recipes:
:doc:`/howto/ecosystem-integration`.

# tutorials/fixed-energy-lineb.org

## Resolve a fixed-energy tunneling path (LI-NEB)


The eOn client selects fixed-energy line-integral nudged elastic band
(=lineb=) calculations with =job = lineb= in =[Main]= and places the seed
path and solver controls under =[Lineb]=.

* Key [Lineb] parameters

- =initial_path= names the multi-frame seed band.
- =energy= sets the turning energy in eV. The resolver retains whether the
  caller explicitly supplied it.
- =opt_tol= and =perp_tol= are mass-weighted force tolerances in =sqrt(eV)=.
  Each defaults to =0.001=.
- =beads= selects the number of harmonic quantum TST replicas. Use =0= for
  the path alone, or at least =2= for the rate calculation.
- =molecular= enables rigid alignment of a free molecule.
- =adjacent_alignment= fits each molecular image to its predecessor. It
  requires =molecular = true=. The default fits molecular images to the first
  image.
- =search_model= selects =direct= (default) or =gpridge= for the band search.
  The latter requires a solver built with gpridge support.
- =linear_seed= joins the two turning points with a straight band. Leave it
  =false= to follow the supplied seed path.
- =projected_verlet= selects velocity-projected Verlet for band optimization.
- =interpolated_force_clock= selects velocity Verlet on the interpolated
  tangential force for the imaginary-time period and bead positions. The
  default uses quadrature.
- =interpolated_hessian= selects image Hessians for the rate prefactor. The
  default computes curvature at the beads.
- =image_hessian_step= sets the finite-difference displacement in Angstrom
  for image Hessians. Zero selects the solver default.
- =endpoint_convergence= applies =opt_tol= to the endpoints and =perp_tol= to
  the interior images.
- =endpoint_kappa= fixes the endpoint force coefficient in =1 / sqrt(eV)=.
  Zero selects the gradient-normalized coefficient based on =endpoint_scale=.
- =result_cache= points to a RocksDB directory so eOn records computed and
  cache-served evaluations separately and supports warm restarts.

* Resolve examples/lineb.ini from the CLI

Run the bundled example from the repository root:

```bash
rgconf resolve --profile eonLegacyIni --ini examples/lineb.ini
```

The output resolves =lineb.energyEv=0.25= and =lineb.beads=0=, both marked
=explicitlySet= from =examples/lineb.ini=, along with =runtime.job=lineb= and
=runtime.temperatureK=200=.

Override any =[Lineb]= setting on the command line using =--lineb-*= flags
at the =cliFlag= layer (higher precedence than =jobConfigFile=):

```bash
rgconf resolve \
  --profile eonLegacyIni \
  --ini examples/lineb.ini \
  --lineb-beads 16 \
  --lineb-interpolated-force-clock true
```

Inspect bounds and units for any LI-NEB field with =rgconf describe=:

```bash
rgconf describe lineb.imageHessianStep
rgconf describe lineb.optTol
```

* Resolve LI-NEB fields from Python

Host integrations that want only the typed LI-NEB subset (keeping GP fit
iterations independent of the band inner proposal budget) call
=resolve_lineb_ini_fields=:

```python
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
```

The C11 ABI exposes the same scoped resolvers via
=rgconf_resolve_lineb_ini_fields_json= and
=rgconf_resolve_lineb_sections_json= in =include/rgconf.h=.

# howto/ecosystem-integration.org

## Integrate rgconf across the ecosystem


=rgconf= is the single source of truth for Cap'n Proto configuration and
potential wire schemas across 13 OmniPotentRPC and TheochemUI repositories.
Each consumer category adopts =rgconf= through the narrowest surface it needs:
Cargo-free Meson schemas for C/C++ engine shims, the C11 ABI or Python
bindings for legacy INI/TOML hosts, and feature-gated =capnp-wire= patch
overlays for Rust solver crates.

* Integration matrix

| Repository group | Repositories | Integration surface | Profile / schema |
|------------------+--------------+---------------------+------------------|
| SSoT | =rgconf= | Workspace crates, CLI, C11 ABI 0.2.0, Python, 15 =.capnp= | All 6 profiles |
| Engine shims | =cpmdc=, =lammpc=, =nwchemc=, =orcac=, =qmcpackc= | Meson =rgconf-schema= overlay (=schema_only=true= on new wraps) | =potential.capnp=, =common.capnp= (protocol minor 7) |
| Surrogate driver | =gpridge= / =gpr_optim= | C11 ABI 0.2.0 / Python + =gpridge.capnp= | =gpridgeLegacyToml=, =gpridgePaper= |
| AKMC / NEB host | =eOn= | C11 ABI 0.2.0 / Python + =eon.capnp= | =eonLegacyIni=, =eonServerYaml= |
| Descriptor crate | =rgdesc= | Rust =capnp-wire= (=rgdesc-conf=) | =descriptor.capnp= (=RgDescConfig=) |
| Rust solvers | =rgmin=, =rgsaddle=, =rgflux=, =amsel=, =spectral-instanton=, =anneal= | Feature =conf= (=rgconf= 0.6.0 =capnp-wire= / text overlay) | =optimizer.capnp=, =band.capnp=, =minmode.capnp=, =rate.capnp=, =dynamics.capnp=, =descriptor.capnp= |
| Python tooling | =rginstanton=, =rgpycrumbs=, =chemparseplot=, =pychum= | Optional Python dependency =rgconf>=0.6.0= | =eonLegacyIni=, =gpridgeLegacyToml= |

* 1. Engine shims via Cargo-free Meson wraps

C and C++ potential servers (=rgpot=, =cpmdc=, =lammpc=, =nwchemc=, =orcac=,
=qmcpackc=) need =potential.capnp= and =common.capnp= without adding Rust or
Cargo to their build graph.

Point a Meson wrap file at a pinned =rgconf= commit or release archive, pass
=schema_only=true=, and consume the =rgconf-schema= dependency variables:

```ini
# subprojects/rgconf.wrap
[wrap-file]
directory = rgconf-0.8.0
source_url = https://github.com/OmniPotentRPC/rgconf/archive/refs/tags/v0.8.0.tar.gz
source_filename = rgconf-0.8.0.tar.gz
source_hash = <sha256-of-release-tarball>

[provide]
dependency_names = rgconf-schema, rgconf
```

```meson
rgconf_schema = dependency(
  'rgconf-schema',
  fallback: ['rgconf', 'rgconf_schema_dep'],
  default_options: ['schema_only=true'],
)

rgconf_schema_dir = rgconf_schema.get_variable('schemadir')
potential_schema  = rgconf_schema.get_variable('potential_schema')
common_schema     = rgconf_schema.get_variable('common_schema')
```

When =schema_only=true=, =rgconf/meson.build= exports =rgconf_schema_dep= and
installs all 15 =.capnp= files without searching for =cargo= or =rustc=.
Repositories that vendor a local copy of =potential.capnp= and =common.capnp=
for offline builds verify byte-for-byte identity against the pinned =rgconf=
subproject in CI.

* 2. gpridge via C11 ABI 0.2.0 and gpridge.capnp

=gpridge= resolves all 130 keys of its =option_surfaces.toml= surface through
the =gpridgeLegacyToml= (and =gpridgePaper=) profile using
=rgconf_resolve_toml_detailed_json= or =rgconf_resolve_toml_with_cli_json=
from =include/rgconf.h=, plus companion schema =gpridge.capnp= (exported via
=rgconf_schema.get_variable('gpridge_schema')=).

Key legacy behaviors encoded directly in =rgconf= so =gpridge= carries zero
duplicate resolution logic:

- *Dual-home run precedence*: when both =[run]= and =[band]= set
  =max_iterations= or =force_tol=, =[run]= wins under =gpridgeLegacyToml=.
- *Boolean-to-enum and sentinel transforms*:
  - =bool_to_geometric_spring=
  - =bool_to_path_init_idpp= and =bool_to_path_init_sidpp= (=sidpp= takes
    precedence over =idpp= when both appear in the same layer)
  - =bool_to_torch_determinism=
  - =negative_as_unset= (converts negative sentinel integers into explicit
    =Unset=)
  - =bool_to_mmf_mode= (=[band.mmf] use_mmf=, added in v0.6.0)
  - =auto_as_unset= (=[band] convergence_force_norm = "auto"=, added in v0.6.0)
- *Legacy TOML enum tokens*: v0.6.0 normalizes legacy enum tokens in =value.rs=.
- *Exact CODATA 2018 paper tolerance*: =gpridgePaper= computes
  =(HARTREE_IN_EV / BOHR_IN_ANGSTROM) / 1000.0= from CODATA 2018 constants
  rather than hardcoding a rounded =0.0514221= literal.
- *Deprecated keys*: =ci_stability_count= and =use_prune= still load and emit
  =ValueStatus::DeprecatedAlias= instead of breaking archived job files.

* 3. eOn via eonLegacyIni, eonServerYaml, and eon.capnp

=eOn= migrates off handwritten config tables and =eon-schema= by calling
=rgconf_resolve_ini_fields_json=, =rgconf_resolve_ini_detailed_json=, and
=rgconf_resolve_lineb_ini_fields_json= (or the Python equivalents) under
=eonLegacyIni= (client) or =eonServerYaml= (server).

- Core physics knobs (=Main=, =Optimizer=, =Refine=, =Nudged Elastic Band=,
  =Saddle Search=, =Lineb=, =Potential=, =Instanton=, =Dynamics=) map to
  canonical =RgConf= fields via INI aliases.
- Host and server sections (=Paths=, =Communicator=, =Distributed Replica=,
  =AMS=, =AMS_ENV=, =AMS_IO=, =ASE_POT=, =ASE_NWCHEM=, =ASE_ORCA=,
  =SocketNWChemPot=, and =[RgpotPot] ranks_per_image=) live in the dedicated
  =eon.capnp= companion (=RgConf.eonLegacy= @46) so eOn-specific plumbing
  does not pollute core physics structs.
- =[Potential] potential = morse_pt= maps to the =morse= arm and =ext_pot=
  maps to the =external= arm on that key only.

* 4. Rust solvers via feature-gated capnp-wire patch overlays

Rust solver crates (=rgmin=, =rgsaddle=, =rgflux=) keep =rgconf= behind an
optional Cargo feature so pure-Rust callers without =capnp= installed remain
unaffected:

```toml
[features]
conf = ["dep:rgconf", "dep:capnp"]

[dependencies]
rgconf = { version = "0.8", features = ["capnp-wire"], optional = true }
capnp = { version = "0.20", optional = true }
```

Every solver crate decodes the corresponding =*Patch= struct
(=OptimizerPatch=, =BandPatch=, =SaddleSearchPatch=, =PafiPatch=,
=OhTstPatch=, =BennettChandlerPatch=, =HyperplaneTiPatch=) and applies only
arms whose =Opt*= union discriminant is =Value(...)=:

- Unset pointers and =Opt*::Unset= arms leave the crate's own default struct
  untouched. For example, =rgmin= keeps its crate-local =Control::default()=
  L-BFGS memory (=10=) unless =lbfgs.memory= is explicitly present in the
  patch.
- Enum variants that a solver does not implement return a typed error
  (such as =ConfError::UnsupportedMethod=) rather than silently falling back.

=rgdesc= exposes a dedicated =rgdesc-conf= bridge crate that consumes
=rgconf::descriptor_capnp::rg_desc_config= directly for both Rust and C ABI
(=rgdesc_plan_from_capnp=) configuration exchange.

# howto/extend-schema.org

## Extend the schema


Third-party tools and domain libraries extend =rgconf= without claiming
ordinals on core =RgConf= structs. Two mechanisms exist depending on whether
you need compile-time wire typing or dynamic passthrough keys.

* Companion schema (typed wire form)

A compiled companion schema -- such as =descriptor.capnp= (=RgDescConfig=),
=gpridge.capnp= (=GpridgeConfig=), or =eon.capnp= (=EonLegacyConfig=) --
declares its own unique Cap'n Proto file ID, imports =common.capnp= and
=rgconf.capnp= via relative paths, and carries its domain structs beside a
=canonical @0 :Rg.RgConf;= field (or links into a reserved root slot when
part of the core bundle):

```capnp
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
```

Compile companion schemas against the installed or subproject =schemadir=:

```bash
capnp compile -I "$(pkg-config --variable=schemadir rgconf)" -oc++ acme.capnp
```

In Rust, enabling =features = ["capnp-wire"]= on =rgconf= compiles all 15
bundled schemas via =build.rs= and re-exports them as =rgconf::*_capnp=
modules so downstream crates can import the exact generated types without
recompiling core schemas.

* Namespaced extension keys (untyped passthrough)

A key that no compiled companion declares is stored as a =ThirdPartyExtension=
entry on =RgConf.extensions= (@39) and =RgConfPatch.extensions= (@24). The
canonical key format is =ext.<namespace>.<name>=:

```ini
[ext.acme]
alpha = 1.5
```

The same namespace works in TOML under =[ext.acme]=. The resolver preserves
the key and its provenance, marks it =mutableLive= so runtime =ParamEdit=
calls succeed, and leaves unit assignment and numerical bounds checking to
the owning consumer until a companion schema is compiled.

* Ordinal stability rules

Cap'n Proto wire compatibility relies on strict ordinal discipline:

- *Never insert a field in the middle of an existing struct.* Append new
  fields at the next unused ordinal only.
- *Never reuse a retired ordinal.* Replace removed fields with =Void=
  placeholders (as done for retired flat rate structs on =RgConf= in 0.2.0)
  so old wire bytes are never decoded as a different type.
- *Preserve single-authority domains.* Do not add top-level =refine=,
  =thermostat=, or redundant =potential.kind= fields; those domains already
  have one canonical owner (see :doc:`/explanation/architecture`).
- *Use Opt presence wrappers on Patch structs.* Never add parallel
  =hasFoo :Bool= flags on new patch structs; =union { unset @0 :Void; value @1 :T; }=
  makes invalid unset-with-value wire states unrepresentable.
- *Bump the schema protocol minor* whenever additive wire fields change
  negotiated capabilities (for example, =potential.capnp= protocol minor 9).

# howto/archive-a-run.org

## Keep the archive of a run


The archive of a run says what the run computed with, and what changed on the
way. Everything in it is an entry of one append-only log after RFC 9162, and
the run signs the log. A part that somebody changes, removes or adds later
does not fit the signature any more.

* What is in it

- Every parameter, with the layer, the file and the line that its value comes
  from.
- Every change of a parameter while the program ran: the step, the old and the
  new value, who asked for it and why, what the program did for it, and the
  state after it when the program gives one.
- The software, the machine and the command line, and the environment variables
  that begin with =RGCONF_=, =RGPKGS_=, =RGPOT_=, =OMP_=, =MKL_=, =OPENBLAS_=,
  =CUDA_= and =SLURM_=.
- The input files, and the files that each checkpoint can start again from.

The value of a secret, such as a token in the environment, is =redacted=. A
file goes in as it is, so a file with a password in it does not belong there.

An archive is a directory:

| Path | Content |
|------+---------|
| =repro/.sidecar/pack= | The log, and the bytes of every file up to 64 MiB. |
| =repro/archive.bin= | All of it in one message, =HydratedRunArchive= in =provenance.capnp=, with a proof for each part. |
| =artifacts/sha256/= | The longer files, each under its SHA-256. |

* Check an archive

The build of the command needs the Cap'n Proto compiler =capnp= on =PATH=.

```bash
cargo install --locked rgconf-cli --features archive
rgconf archive verify run --key "$KEY"
```

=KEY= is the line with the key that the run has shown at its start. The run
below is the example of :doc:`/howto/steer-a-run`.

```text
run c41f04fb-253a-4f98-9b66-421e553f45ea
started 2026-12-23T08:24:01Z
profile rgconfCanonical
artifact reactantStructure start.xyz, 656 bytes, sha256 9276587f11e8bc248c6393e1183ddf43ada90dae672dc18ab6bfdb78b49a4566
edit step 0.0 after 1 force evaluation: optimizer.maxAtomMoveAngstrom from 0.2 to 0.02 (userRpcControl, ada: the atoms jump too far)
edit step 0.0 after 1 force evaluation: processSearch.minimizationOffsetAngstrom from 0.2 to 0.02 (derived:optimizer.maxAtomMoveAngstrom)
log rgconf.omnipotent.rpc/run/c41f04fb-253a-4f98-9b66-421e553f45ea with 7 entries, root frF6A575Zu7n1xX9axXwyQCzTuRWxSzxF6U2kTnNgmA=
key rgconf.omnipotent.rpc/run/c41f04fb-253a-4f98-9b66-421e553f45ea+f38bbaec+AV7Y4T3+hOMQAyC6+oYSlrFlPKLbONqsAO6LPZ9HfXRo
```

The command looks at the signatures, at the proof of each part, at the hash of
each file, and whether each change starts from the value before it. It ends
with exit code 1 when something is wrong:

| What happened | Message |
|---------------+---------|
| Another run, or somebody else, wrote the archive | =rfc9162 log: tiles: signature: no trusted key signed the note= |
| The message was changed | =run archive: the message says something else than the log= |

Without =--key= the archive names its key itself. The check then says that all
of it was written by one hand, and not by whose.

* Complete the archive of a run that stopped

A change is in the log, on the disk and signed, before the program goes on
with it. The message =repro/archive.bin= is written at the start, at a
checkpoint and at the end. After a run that was killed the message is behind
the log, and =verify= says so:

```text
rgconf: the log has 3 more entries; `rgconf archive hydrate run` takes them into the archive
```

```bash
rgconf archive hydrate run
```

This needs no key, because the log has its own signature.

* Write one from a program

The feature =capnp-wire= of the crate =rgconf= has the module
=rgconf::archive=. A program that can be steered has an archive already, and
needs none of this.

```rust
use rgconf::archive::{
    run_origin, Artifact, ArtifactRole, Occasion, Position, RunArchive, RunInputs, Signer,
};
use rgconf::input::assign_key;
use rgconf::{apply_change, ConfigLayer, EditOrigin, ParamValue, Profile, Resolver};

fn compute(uuid: &str) -> Result<(), Box<dyn std::error::Error>> {
    let mut resolver = Resolver::new(Profile::RgconfCanonical);
    let job = std::fs::read_to_string("job.toml")?;
    resolver.merge_toml(ConfigLayer::JobConfigFile, &job, "job.toml")?;
    let mut run = resolver.resolve()?;

    let atoms = Artifact::file(ArtifactRole::ReactantStructure, "start.con", "start.con");
    let inputs = RunInputs::new(uuid)
        .with_config_files(["job.toml"])
        .with_args(std::env::args())
        .with_environment(std::env::vars())
        .with_artifacts(vec![atoms]);
    let signer = Signer::from_pem_file(&run_origin(uuid)?, "run.pem".as_ref())?;
    let mut archive = RunArchive::begin("run", &inputs, &run, signer)?;

    // The program computes. At step 40 it takes shorter steps.
    let position = Position {
        outer_iteration: 40,
        ..Position::default()
    };
    let shorter = ParamValue::Float(0.05);
    let shorter = assign_key("optimizer.maxAtomMoveAngstrom", shorter, "trust radius", 1)?;
    let edits = apply_change(&mut run, &[shorter], EditOrigin::TrustRadiusAdapt)?;
    let occasion = Occasion::new(position, "trust radius", "the energy went up");
    archive.record(&edits, &occasion)?;

    archive.finish()?;
    Ok(())
}
```

- The key is an Ed25519 key. =openssl genpkey -algorithm ed25519 -out run.pem=
  makes one. A program can also make up a key that it forgets at the end: then
  nobody can add to the log later. Whoever checks the archive needs the line
  with the public key, =archive.key().to_text()=, in both cases.
- =rgconf::archive::cyclonedx_manifest= turns a CycloneDX document into the
  list of software for =RunInputs::with_sbom=.
- =RunArchive::checkpoint= writes a complete archive of the run so far to
  another directory, together with the files to start again from.

* Start again from a checkpoint

```rust
use rgconf::archive::{ArtifactRole, RunInputs, RunRecord, Verifier};
use rgconf::{ConfigLayer, Resolution, Resolver};

fn restart(
    uuid: &str,
    key: Verifier,
    args: &[String],
) -> Result<(Resolution, Vec<u8>, RunInputs), Box<dyn std::error::Error>> {
    let before = RunRecord::open("saved", &[key])?;

    let mut resolver = Resolver::new(before.profile);
    resolver.merge_assignments(ConfigLayer::UserGlobalToml, before.assignments()?)?;
    resolver.merge_args(args)?;

    let mut files = before.artifacts.iter();
    let atoms = files.rfind(|file| file.role == ArtifactRole::CheckpointState);
    let atoms = before.bytes(atoms.ok_or("the archive has no checkpoint in it")?)?;

    let inputs = RunInputs::new(uuid).with_parent(&before);
    Ok((resolver.resolve()?, atoms, inputs))
}
```

=assignments= has the parameters that a user or a change had given a value. In
a low layer they give way to what the new command line says. With
=with_parent= the archive of the new run has the signed checkpoint of the run
that it continues.

* Read it from another language

=repro/archive.bin= has the standard framing of a Cap'n Proto stream, so every
language with Cap'n Proto reads it. The compiler shows it as text:

```bash
capnp decode -I "$(pkg-config --variable=schemadir rgconf)" \
  "$(pkg-config --variable=schemadir rgconf)/provenance.capnp" \
  HydratedRunArchive < run/repro/archive.bin
```

# howto/steer-a-run.org

## Steer a program while it runs


A program that uses =rgconf::steer= answers between two of its steps. The user
who started it can look at its parameters, change them, pause it, and have a
checkpoint written. It listens at a Unix socket, and only to processes of the
same user.

A new value gets the same checks, and the same message when it is refused, as
in a configuration file. A change that is accepted is in the signed log of the
run before the answer comes. :doc:`/howto/archive-a-run` says how to
read that log.

* Install the command

The build needs the Cap'n Proto compiler =capnp= on =PATH=. Steering works on
Unix only.

```bash
cargo install --locked rgconf-cli --features steer
```

* Start a program

The repository has an example that relaxes 13 Lennard-Jones atoms. The
parameter =serve.controlUnixSocket= says where it listens. Without a path a run
cannot be steered.

```bash
openssl genpkey -algorithm ed25519 -out run.pem
cargo run -p rgconf --features steer --example steered_minimization -- \
  --archive "$PWD/run" --key run.pem --pause \
  --set serve.controlUnixSocket="$PWD/run.sock"
```

It writes its number, its key and its socket, and because of =--pause= it waits
before the first step:

```text
run f078d4f8-416a-4f78-bb07-f71639e9f15f
key rgconf.omnipotent.rpc/run/f078d4f8-416a-4f78-bb07-f71639e9f15f+14e194c7+AZFFiDEmnjNDa3Tcg+enzuHaoJ4GtnnSdZSWWfWwSu+j
socket /work/lj13/run.sock
```

Keep the line with the key. It tells later whether an archive comes from this
run.

* Look at the parameters

```bash
rgconf steer run.sock snapshot
```

```text
paused at step 0.0 after 1 force evaluation
log rgconf.omnipotent.rpc/run/f078d4f8-416a-4f78-bb07-f71639e9f15f with 4 entries, root i2CLmQuIBeQd9g+K/mYjucQxisxcjm1BN7X73BBAqfE=
key rgconf.omnipotent.rpc/run/f078d4f8-416a-4f78-bb07-f71639e9f15f+14e194c7+AZFFiDEmnjNDa3Tcg+enzuHaoJ4GtnnSdZSWWfWwSu+j
band.spring.ewKMinEvPerAngstrom2=0.5
band.zoom.triggerForceEvPerAngstrom=0.1
lineb.optTolSqrtEv=0.001
lineb.perpTolSqrtEv=0.001
potential.arm=lj
serve.controlUnixSocket=/work/lj13/run.sock
```

The list has the parameters that differ from the default of the schema.
=snapshot= with the names of parameters shows these and nothing else. A
snapshot shows the last step boundary and does not wait for the next one.

* Change parameters

```bash
rgconf steer run.sock set optimizer.maxAtomMoveAngstrom=0.02 \
  --reason "the atoms jump too far"
```

```text
step 0.0 after 1 force evaluation: optimizer.maxAtomMoveAngstrom from 0.2 to 0.02 (userRpcControl, ada: the atoms jump too far)
step 0.0 after 1 force evaluation: processSearch.minimizationOffsetAngstrom from 0.2 to 0.02 (derived:optimizer.maxAtomMoveAngstrom)
```

The second parameter follows from the first one, so it changes too. =set= takes
several ~KEY=VALUE~ pairs and changes all of them or none. =unset KEY= takes a
parameter back to its default, or to the value that follows from the others.

A change that is refused leaves the run as it was, and the command ends with
exit code 1:

| Asked for | Answer |
|-----------+--------|
| ~optimizer.maxAtomMoveAngstrom=-1~ | =CLI:1:1: optimizer.maxAtomMoveAngstrom: value -1 is not above the exclusive minimum 0= |
| ~runtime.job=dynamics~ | =`runtime.job` is restartOnly and cannot change during a live run= |
| ~band.imageCount=9~ | =CLI:1:1: band.imageCount: this program does not take another value of the parameter while it runs= |

* Pause, save and go on

```bash
rgconf steer run.sock pause
rgconf steer run.sock checkpoint saved
rgconf steer run.sock resume
```

=checkpoint= makes a directory with a complete archive of the run so far, and
with the files that the program can start again from. The example does that with

```bash
cargo run -p rgconf --features steer --example steered_minimization -- \
  --restart saved --archive "$PWD/again"
```

and comes to the same energy, to the last digit, as the run that went on.

* Options of the command

| Option | Meaning |
|--------+---------|
| =--reason TEXT= | Why the parameters change. It goes into the log. For =set= and =unset=. |
| =--at ITERATION= | Waits for this outer iteration before the change. For =set= and =unset=. |
| =--wait SECONDS= | Gives up after this time and takes the request back. Otherwise the command waits for as long as a step takes. |
| =--key LINE= | A key that may sign the log of the run. Without one, the command believes the key that the run names. |

* Make a program steerable

The program implements =Host= and calls =Steering::boundary= between two steps.
All methods of =Host= run in the thread that calls =boundary=, so they need no
lock.

```rust
use rgconf::archive::{run_origin, Position, RunInputs, Signer};
use rgconf::steer::{Host, Steering};
use rgconf::{Edit, EditAction, Error, ParamValue, Resolution};

const MAX_MOVE: &str = "optimizer.maxAtomMoveAngstrom";

struct Solver {
    steps: u64,
    max_move: f64,
    // The atoms, the forces, the history of the optimizer.
}

impl Host for Solver {
    fn position(&self) -> Position {
        Position {
            outer_iteration: self.steps,
            ..Position::default()
        }
    }

    // The parameters that the solver looks at again.
    fn can_change(&self, key: &str) -> bool {
        key == MAX_MOVE
    }

    // Takes over a change. An error refuses it.
    fn apply(&mut self, _: &[Edit], run: &Resolution) -> Result<Vec<EditAction>, Error> {
        match run.require(MAX_MOVE)?.value {
            ParamValue::Float(value) => self.max_move = value,
            ref other => return Err(Error::message(format!("{MAX_MOVE} is {other}"))),
        }
        Ok(Vec::new())
    }
}

fn compute(
    mut solver: Solver,
    run: Resolution,
    uuid: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let signer = Signer::from_pem_file(&run_origin(uuid)?, "run.pem".as_ref())?;
    let mut steering = Steering::begin("run", &RunInputs::new(uuid), run, signer)?;
    steering.serve(&solver)?;
    loop {
        steering.boundary(&mut solver)?;
        if solver.is_done() {
            break;
        }
        solver.step();
    }
    steering.finish()?;
    Ok(())
}
```

- Each =Edit= names in =actions= what its change calls for, such as
  =ResetLbfgsHistory=. =apply= gives back what the program has done, and the log
  keeps that.
- =Host::state= and =Host::restart_files= have an empty default. The first one
  goes into the log with each change, the second one into a checkpoint.
- A hook of the program itself changes parameters with =Steering::change=.
- =Steering::with_longest_pause= ends a pause that everybody has forgotten.
- Of a parallel program one process serves, and passes a change on to the others
  in =Host::apply=.

=crates/rgconf-core/examples/steered_minimization/= has the whole program.

* Call it from another language

What goes over the socket is the interface =RuntimeControl= in
=provenance.capnp=, so every language with Cap'n Proto RPC can call it. In
Python with =pycapnp=, and with the schemas of an installed =rgconf=:

```python
import asyncio
import subprocess

import capnp

schema = subprocess.check_output(
    ["pkg-config", "--variable=schemadir", "rgconf"], text=True
).strip()
provenance = capnp.load(f"{schema}/provenance.capnp")
root = capnp.load(f"{schema}/rgconf.capnp")


async def main():
    stream = await capnp.AsyncIoStream.create_unix_connection(path="run.sock")
    run = capnp.TwoPartyClient(stream).bootstrap().cast_as(provenance.RuntimeControl)

    now = await run.getSnapshot()
    print("step", now.outerIteration)

    patch = root.RgConfPatch.new_message()
    patch.optimizer.maxAtomMoveAngstrom.value = 0.05
    answer = await run.applyPatch(
        patchBytes=patch.to_bytes(),
        actor="ada",
        reason="far from the minimum",
        applyAtIteration=0,
    )
    if not answer.accepted:
        print(answer.message)
    for edit in answer.appliedEdits:
        print(edit.canonicalKey, edit.oldValue.float64Val, edit.newValue.float64Val)


asyncio.run(capnp.run(main()))
```

A parameter that has no member of its own in =RgConfPatch= is set through its
key in =RgConfPatch.assignments=. The Rust client =rgconf::steer::Client= also
checks what the run says about its log: the signature, that the log has only
grown, and that the change is in it.

* Limits

- A change, a pause and a checkpoint wait for the next step boundary.
- A run serves at most 64 callers at a time and 64 requests that wait for a step
  boundary. It keeps at most 64 patches for a later iteration.
- A patch has at most 1 MiB, with its name and its reason.
- The socket is on the machine of the run. On a cluster, log in to that node.
- The path of a socket has room for about 100 characters.
- A run that was killed leaves its socket file. The next run with the same path
  replaces it.
- The part of the program is in the Rust crate only. The C ABI and the Python
  module do not have it.

# howto/deprecation.org

## Deprecation and migration plan


=eon-schema=, =OmniPotentRPC/potentials-schema=, and handwritten solver
parameter tables are inputs to =rgconf=. They are retired as parallel sources
of truth while existing job files keep loading through versioned aliases and
compatibility profiles.

* Alias deprecation lifecycle

A removed or unconsumed key stays registered as a deprecated =SourceAlias=
(~deprecated = true~, ~deprecationNote = "..."~). The resolver still accepts
it so historical job files do not fail immediately, and tags the resolved
field with =ValueStatus::DeprecatedAlias=.

Current deprecated aliases in v0.8.0 (=gpridge.capnp= =GpridgeDeprecated=):

| Legacy key | Sections / CLI | Status | Note |
|------------+----------------+--------+------|
| =ci_stability_count= | =[band]=, =[band.mmf]= | =deprecatedAlias= | Ignored by the solver; remove from job files. |
| =use_prune= | =[band]=, =[run]=, =--use-prune= | =deprecatedAlias= | Ignored by the solver; remove from job files. |

The removal sequence for any legacy alias is:

1. Ship =rgconf= resolution in every client that reads those legacy sections.
2. Retain the alias for at least one minor release while jobs log the
   canonical key beside the deprecated spelling.
3. Delete the alias metadata only after that deprecation release, without
   shifting or reusing any Cap'n Proto field ordinal underneath.

* Retiring eon-schema

The eOn INI sections (=Main=, =Optimizer=, =Refine=, =Nudged Elastic Band=,
=Saddle Search=, =Lineb=, =Potential=, =Instanton=, =AKMC=, =Coarse Graining=,
=amsel=, plus host sections in =eon.capnp=) resolve directly through
=SourceAlias= annotations on =RgConf= and =EonLegacyConfig= (=RgConf.eonLegacy=
@46).

=rgconf= does not import =eon-schema=; the catalog alias table and
=eonLegacyIni= / =eonServerYaml= profiles are the complete migration layer.

* Consolidating potentials-schema onto potential.capnp

=potential.capnp= (file ID =@0xbd1f89fa17369103=) is the single authoritative
potentials schema, replacing =OmniPotentRPC/potentials-schema= and its
per-repo diffs. =rgpot=, =cpmdc=, =lammpc=, =nwchemc=, =orcac=, and =qmcpackc=
consume =potential.capnp= and =common.capnp= via the =rgconf-schema= Meson
subproject (~schema_only=true~).

The active union arm on =PotentialConfig= selects the backend; there is no
parallel =kind= field. New backends append a new union arm at the next free
ordinal.

** Protocol minor evolution (minors 3 through 9)

| Protocol minor | Release | Additive wire changes |
|----------------+---------+-----------------------|
| Minor 3 | 0.2.0 | =Capabilities.Operation.neighbors= (@11); =Potential.neighbours= (@13), =calculateHvp= (@14). |
| Minor 4 | 0.2.0 | =NeighborRequest= gains =shell= (=NeighborShell=), =binEdge=, =origin=, =excludeSelfImages= (@12--@15); format/cut constants. |
| Minor 5 | 0.2.0 | =PotentialConfig.orca= (@31), =PotentialConfig.qmcpack= (@32); =PotentialResult.energyUncertainty= (@33), =energySamples= (@34), =forcesValid= (@35); =Capabilities.energyStochastic= (@20). |
| Minor 6 | 0.3.0 | =Capabilities.periodic= (@21, =PeriodicSupport=, default =unknown=). Missing field and explicit =unknown= decode identically. |
| Minor 7 | 0.4.0 | =PotentialConfig.eamTable= (@33, =EamTableParams=), =PluginPotentialParams.paramsPath=, and =LammpcMdPatch=. |
| Minor 8 | 0.7.0 | =GprParams.enginePath= (@5) and =GprParams.model= (@6, =GprModelParams=); =GprParams.oracle= may stay unset when =model= is set. |
| Minor 9 | unreleased | =ForceInput.periodic= (@15), one flag per box row, empty for a system that repeats along all three; =Capabilities.openAxes= (@22, =OpenAxisSupport=, default =unknown=). |

** One-time 0.1.0 -> 0.2.0 ordinal alignment

When =potential.capnp= absorbed =potentials-schema= at 0.2.0, it kept the
existing ordinals for =composite= (18), =d2= (19), =d2cpmd= (20),
=mullerBrown= (21), =ForceInput.hasOrbitalKey= (10), =orbitalKey= (11),
=D4Params.periodic=, and =hasCharge= flags. Seven =rgconf= 0.1.0 members
moved to open ordinals:

| Member | 0.1.0 ordinal | Current ordinal |
|--------+---------------+-----------------|
| =PotentialConfig.gpr= | 18 | 27 |
| =PotentialConfig.potlib= | 19 | 28 |
| =PotentialConfig.external= | 20 | 29 |
| =PotentialConfig.plugin= | 21 | 30 |
| =ForceInput.hessianDisplacement= | 10 | 12 |
| =ForceInput.wantStress= | 11 | 13 |
| =ForceInput.wantHessianVector= | 12 | 14 |

Canonical keys, INI/TOML aliases, and resolved =potential.arm= strings did
not change. Any binary Cap'n Proto message encoded against the 0.1.0 schema
must be re-encoded from its text or resolved representation.

* Upstream defaults must agree

Fields that still exist only as comments or C++ header structs stay tracked
in =generated/parameter_map.tsv= (rendered at
:doc:`/reference/source-parameter-map`) until a released schema field
replaces them. Source defaults are verified against pinned upstream commits:
for example, Lennard-Jones and Morse =switchWidth= literals are =0.0=,
matching =LJConfig.switch_width=, =LJClusterConfig.switch_width=,
=MorseConfig.switch_width=, and the long-range dispersion switch in =rgpot=.

# reference/schemas.org

## Bundled Cap'n Proto schemas


=rgconf= bundles 15 Cap'n Proto schemas under
=crates/rgconf-core/schema/=. Together they define 1,803 canonical parameters
across 45 domains, 1,151 INI/TOML/JSON aliases, and 386 CLI flags.

* All 15 bundled schema files

| Schema file | Cap'n Proto file ID | Structs | Enums | Primary role and consumers |
|-------------+---------------------+---------+-------+----------------------------|
| =band.capnp= | =@0xd782940f9a21b305= | 25 | 9 | NEB, climbing image, springs, geodesic/SIDPP path init, zoom, =BandMetricConfig= (@16), LI-NEB (=rgsaddle=, =gpridge=, =eOn=). |
| =common.capnp= | =@0xd782940f9a21b301= | 28 | 8 | =SchemaVersion=, =CompatibilityProfile=, =DimensionKind=, =CanonicalUnit=, =FieldMeta=, =Opt*= presence wrappers, =CellConfig=, =NeighborListConfig=. |
| =convergence.capnp= | =@0xd782940f9a21b302= | 3 | 1 | =ForceNorm=, =ConvergenceCriteria=, =ConvergencePatch= shared by optimizer, band, and saddle search (=rgmin=, =rgsaddle=). |
| =descriptor.capnp= | =@0x9c4e7f2a8b1d3051= | 18 | 5 | Companion =RgDescConfig=: SOAP, ACE (=aceNu3=), inverse-distance/Morse pair, Steinhardt, pullback (=rgdesc=, =rgsaddle=, =eOn=). |
| =dynamics.capnp= | =@0xd782940f9a21b308= | 30 | 5 | MD integrators, thermostats, instanton, AKMC, coarse graining, basin hopping, replica exchange, TAD, hyperdynamics, =amsel= (=eOn=, =rgflux=). |
| =eon.capnp= | =@0x9e0a4c71d28f5b31= | 9 | 0 | Companion =EonLegacyConfig= (=RgConf.eonLegacy= @46): Paths, Communicator, Distributed Replica, AMS, ASE calculators, SocketNWChemPot, MPI layout (=eOn=). |
| =gpridge.capnp= | =@0xdb9dd5c47d0cf5a1= | 5 | 4 | Companion =GpridgeConfig=: =GpridgeBandExtensions=, =VibrationalStencil=, =GpridgeRunConfig=, =LegacyDimerWireExtras=, =GpridgeDeprecated= (=gpridge=). |
| =minmode.capnp= | =@0xd782940f9a21b306= | 25 | 5 | Minimum-mode following, dimer, Lanczos, GPR dimer, ARTn, growing string, IRC, saddle search (=rgsaddle=, =gpridge=, =eOn=). |
| =optimizer.capnp= | =@0xd782940f9a21b303= | 41 | 12 | L-BFGS, FIRE/FIRE2, CG, QuickMin, SD, ODE12r, RTR, SAMM, preconditioners, line searches, handoff (=rgmin=, =rgsaddle=, =eOn=). |
| =potential.capnp= | =@0xbd1f89fa17369103= | 133 | 27 | Authoritative potentials RPC & config schema (protocol minor 9): LJ, Morse, EAM table, CPMD, LAMMPS, NWChem, ORCA, QMCPACK, metatomic, UMA, plugin (=rgpot=, 5 shims). |
| =provenance.capnp= | =@0xd782940f9a21b309= | 18 | 9 | =ConfigLayer=, =ValueStatus=, provenance records, RFC 9162 log records, the archive of a run (=HydratedRunArchive=), steering (=RuntimeControl=), =ThirdPartyExtension=. |
| =rate.capnp= | =@0xd782940f9a21b30c= | 94 | 9 | Flux and rate calculators: =PafiConfig=, =BennettChandlerConfig=, =OhTstConfig=, =HyperplaneTiConfig=, =FfsConfig= and patches (=rgflux=). |
| =refine.capnp= | =@0xd782940f9a21b304= | 13 | 3 | Handoff and refinement triggers: OCI-NEB, MMF/dimer refinement, saddle refinement (=rgsaddle=, =gpridge=, =eOn=). |
| =rgconf.capnp= | =@0xd782940f9a21b30a= | 15 | 3 | Root =RgConf= and presence-aware =RgConfPatch=, =JobKind= (32 jobs), =RuntimeConfig=, =extensions= (@39), =eonLegacy= (@46), =RgConfPatch.assignments= (@32). |
| =surrogate.capnp= | =@0xd782940f9a21b30b= | 24 | 10 | GP surrogate kernels, SCG/Adam/prior controls, uncertainty, acquisition, trust region, linear algebra, CUTLASS plugin (=gpridge=). |

* Catalog domain distribution (1,803 parameters across 45 domains)

Top 15 domains by canonical parameter count (inspected directly from
=rgconf_catalog_json()=):

| Domain prefix | Parameter count | Primary schema |
|---------------+-----------------+----------------|
| =potential= | 378 | =potential.capnp= |
| =saddleSearch= | 330 | =minmode.capnp= |
| =band= | 242 | =band.capnp= |
| =instanton= | 119 | =dynamics.capnp= |
| =optimizer= | 115 | =optimizer.capnp= |
| =ohTst= | 90 | =rate.capnp= |
| =eonLegacy= | 51 | =eon.capnp= |
| =surrogateGp= | 46 | =surrogate.capnp= |
| =descriptor= | 43 | =descriptor.capnp= |
| =pafi= | 43 | =rate.capnp= |
| =bennettChandler= | 33 | =rate.capnp= |
| =lineb= | 26 | =dynamics.capnp= |
| =dynamics= | 22 | =dynamics.capnp= |
| =runtime= | 20 | =rgconf.capnp= |
| =gpridge= | 19 | =gpridge.capnp= |

The remaining 30 domains contribute 226 parameters (=basinHopping= 18,
=coarseGraining= 14, =hyperplaneTi= 14, =amsel= 12, =prefactor= 12, =units= 12,
=trust= 11, =ffs= 10, =acquisition= 9, =akmc= 9, =structureComparison= 9,
=hyperdynamics= 8, =serve= 8, =uncertainty= 8, =conIo= 7, =kdb= 7,
=replicaExchange= 7, =debug= 6, =hessian= 6, =linearAlgebra= 6, =pullback= 6,
=bgsd= 5, =parallelReplica= 5, =processSearch= 4, =recycling= 3,
=schemaVersion= 3, =tad= 3, =ira= 2, =activeProfile= 1, =rateSchema= 1).

* Rust capnp-wire modules

Enabling =features = ["capnp-wire"]= on the =rgconf= crate compiles all 15
schemas at build time via =capnpc= 0.20 and exports one module per schema:

- =rgconf::band_capnp=
- =rgconf::common_capnp=
- =rgconf::convergence_capnp=
- =rgconf::descriptor_capnp=
- =rgconf::dynamics_capnp=
- =rgconf::eon_capnp=
- =rgconf::gpridge_capnp=
- =rgconf::minmode_capnp=
- =rgconf::optimizer_capnp=
- =rgconf::potential_capnp=
- =rgconf::provenance_capnp=
- =rgconf::rate_capnp=
- =rgconf::refine_capnp=
- =rgconf::rgconf_capnp=
- =rgconf::surrogate_capnp=

* Meson rgconf-schema dependency variables

Both =meson.override_dependency('rgconf-schema', ...)= (available with
=-Dschema_only=true= and zero Rust/Cargo toolchain) and installed =rgconf.pc=
expose schema paths:

| Variable | Value in subproject / install |
|----------+-------------------------------|
| =schemadir= | =<subproject>/crates/rgconf-core/schema= (or =${datadir}/rgconf/schema= via =rgconf.pc=) |
| =potential_schema= | =<schemadir>/potential.capnp= |
| =common_schema= | =<schemadir>/common.capnp= |
| =gpridge_schema= | =<schemadir>/gpridge.capnp= |
| =eon_schema= | =<schemadir>/eon.capnp= |

# reference/parameters.org

## Parameters, profiles, units, and APIs


This reference summarizes the compatibility profiles, derived value rules,
CODATA 2018 unit system, CLI subcommands, Rust crate exports, C11 ABI 0.2.0
functions, and Python module API in =rgconf= v0.8.0.

* Compatibility profiles

| Profile name | CLI / parser aliases | Key default policy |
|--------------+----------------------+--------------------|
| =rgconfCanonical= | =canonical= | System-size-independent =maxAtomL2= across optimizer, band, and saddle search. |
| =eonLegacyIni= | =eon-legacy-ini= | Optimizer uses =l2Euclidean= (=0.01 eV/Angstrom=); band and saddle use =maxAtomL2=; unset band force inherits optimizer force; LI-NEB tolerances default to =0.001 sqrt(eV)=. |
| =eonServerYaml= | =eon-server-yaml= | Selects =akmcProcessSearch= job and =external= potential matching =eon/config.yaml=. |
| =gpridgePaper= | =gpridge-paper= | ~modelProfile = gprdZbl~, 10 total images (=nimages + 2=), band force tolerance computed from CODATA 2018 =(HARTREE_IN_EV / BOHR_IN_ANGSTROM) / 1000.0= (not rounded =0.0514221=). |
| =gpridgeLegacyToml= | =gpridge-legacy-toml= | ~modelProfile = extended~, 10 total images, band force tolerance =0.05 eV/Angstrom=, ~maxIterations = 200~, =[run]= wins over =[band]= for shared keys, legacy TOML boolean transforms and v0.6.0 enum-token normalization active. |
| =aseDropin= | =ase-dropin= | ASE =fmax= (=maxAtomL2= at =0.05 eV/Angstrom=) and ~maxstep = 0.2 Angstrom~. |

* Derived value formulas

When the caller leaves a derived parameter unset, the resolver evaluates its
formula instead of copying the raw Cap'n Proto literal default:

| Canonical key | Schema literal | Runtime formula when unset |
|---------------+----------------+----------------------------|
| =band.zoom.triggerForceEvPerAngstrom= | =0.5= | =band.convergence.forceToleranceEvPerAngstrom * band.zoom.triggerForceMultiplier= (multiplier defaults to =10=). |
| =band.spring.ewKMinEvPerAngstrom2= | =0.972= | =0.1 * band.spring.constantEvPerAngstrom2=. |
| =band.convergence.forceToleranceEvPerAngstrom= (=eonLegacyIni=) | =0.01= | Copies resolved =optimizer.convergence.forceToleranceEvPerAngstrom= when band tolerance is unset. |

* CODATA 2018 units and physical dimensions

=rgconf::units= defines 16 =Dimension= variants and 33 =Unit= variants backed
by exact CODATA 2018 conversion constants (~BOHR_IN_ANGSTROM = 0.529177210903~,
~HARTREE_IN_EV = 27.211386245988~, ~EV_IN_KJ_PER_MOL = 96.48533212331002~,
~EV_PER_ANGSTROM3_IN_GPA = 160.2176634~,
~EON_TIME_UNIT_IN_FEMTOSECONDS = 10.1805055~,
~ATOMIC_TIME_UNIT_IN_FEMTOSECONDS = 0.024188843265857~,
~ELECTRON_MASS_IN_AMU = 0.000548579909065~, ~KCAL_IN_KJ = 4.184~):

| Dimension | Canonical unit | Supported =Unit= variants |
|-----------+----------------+---------------------------|
| =Dimensionless= | =none= | =none= |
| =Length= | =angstrom= | =angstrom=, =bohr=, =nanometer= |
| =Energy= | =ev= | =ev=, =hartree=, =rydberg=, =kjPerMol=, =kcalPerMol= |
| =Time= | =femtosecond= | =femtosecond=, =picosecond=, =second=, =eonTimeUnit=, =atomicTimeUnit= |
| =Force= | =evPerAngstrom= | =evPerAngstrom=, =hartreePerBohr= |
| =ForceConstant= | =evPerAngstrom2= | =evPerAngstrom2=, =hartreePerBohr2= |
| =PressureStress= | =evPerAngstrom3= | =evPerAngstrom3=, =hartreePerBohr3=, =gpa= |
| =Angle= | =radian= | =radian=, =degree= |
| =Mass= | =amu= | =amu=, =electronMass= |
| =Temperature= | =kelvin= | =kelvin= |
| =Charge= | =elementaryCharge= | =elementaryCharge= |
| =Frequency= | =invCm= | =invCm= |
| =Dipole= | =debye= | =debye= |
| =Memory= | =megabyte= | =megabyte=, =gigabyte= |
| =MassWeightedForce= | =sqrtEv= | =sqrtEv= |
| =InverseRootEnergy= | =invSqrtEv= | =invSqrtEv= |

=convert_stress= additionally converts between
=StressSign::CauchyPositiveTensile= (ASE / solid-state NEB convention) and
=StressSign::VirialPositiveCompressive= (i-PI / OpenCPMD convention).

* CLI subcommands (rgconf-cli)

| Command | Behavior |
|---------+----------|
| =rgconf resolve [--profile NAME] [--ini PATH] [--toml PATH] [--lineb-* ...]= | Resolves layered inputs and prints every field whose status is not =defaultValue=. |
| =rgconf explain [--profile NAME] [--ini PATH] [--toml PATH] [--lineb-* ...]= | Prints all 1,803 resolved fields, appends them to an RFC 9162 log, and verifies =inclusion_ok(0)=. |
| =rgconf validate [--profile NAME] [--ini PATH] [--toml PATH] [--lineb-* ...]= | Runs full resolution and bounds validation, exiting non-zero on any error. |
| =rgconf describe <canonical-key>= | Prints the catalog entry (type, documentation, unit, bounds, CLI flags) for one key. |
| =rgconf cite=, =rgconf cite --list=, =rgconf cite --bibtex= | Prints Meerkat citation entries (=--list= and the bare subcommand) or BibTeX (=--bibtex=). Global =--no-cite= and =RGCONF_NO_CITE= / =RG_NO_CITE= / =NO_CITE= suppress emission. =explain=, =archive= and =steer= record =rgconf_software= and =rfc9162_ct=. |
| =rgconf archive verify DIR [--key LINE]...= | Checks the archive of a run against its signed log, and prints its files, its changes and its key. Feature =archive=. |
| =rgconf archive hydrate DIR= | Completes the archive of a run that stopped. Feature =archive=. |
| =rgconf steer SOCKET snapshot [KEY]...= | Prints how far a running program is and the parameters that differ from the schema, or those that are named. Feature =steer=. |
| =rgconf steer SOCKET set KEY=VALUE... [--reason TEXT] [--at ITERATION]=, =unset KEY...= | Changes parameters of a running program at its next step boundary. Feature =steer=. |
| =rgconf steer SOCKET pause=, =resume=, =checkpoint DIR= | Pauses a running program, lets it go on, or has the archive of the run so far written to =DIR=. Feature =steer=. |

=archive= and =steer= are features of =rgconf-cli= that need the Cap'n Proto
compiler =capnp= for the build; =steer= includes =archive= and works on Unix
only. Every =steer= command also takes =--wait SECONDS= and =--key LINE=. See
:doc:`/howto/archive-a-run` and :doc:`/howto/steer-a-run`.

* Public Rust crate exports (rgconf)

- Core resolver: =Resolver=, =Resolution=, =ResolvedField=, =Profile=,
  =ConfigLayer=, =ValueStatus=, =ParamValue=, =Error=, =Located=.
- Runtime edits and provenance: =apply_change=, =Edit=, =apply_edit=,
  =ParamEdit=, =EditOrigin=, =EditAction=, =ProvenanceLog=,
  =UPSTREAM_PATCHES=, and =canonical= for the canonical form of a Cap'n Proto
  message.
- Units: =Unit=, =StressSign=, =convert=, =convert_stress=.
- Typed config structs (all =#[non_exhaustive]=, implementing =Default= and
  =with_*= setters): =RuntimeConfig=, =ConvergenceConfig=, =OptimizerConfig=,
  =LbfgsConfig=, =FireConfig=, =HandoffConfig=, =BandConfig=, =SpringConfig=,
  =ClimbingImageConfig=, =UnitSystem=, =RgConf=.
- Feature-gated =capnp-wire=: all 15 generated =*_capnp= modules (see
  :doc:`/reference/schemas`), =wire= (parameters and patches as messages)
  and =archive= (=RunArchive=, =RunRecord=, =hydrate=).
- Feature-gated =steer= (includes =capnp-wire=; Unix only): =steer= (=Host=,
  =Steering=, =Client=).

* C11 ABI 0.2.0 (include/rgconf.h)

Compile-time contract: ~RGCONF_ABI_VERSION_MAJOR=0~,
~RGCONF_ABI_VERSION_MINOR=2~, ~RGCONF_ABI_VERSION_PATCH=0~, packed
~RGCONF_ABI_VERSION=0x000200~. All 16 exported functions:

| Function | Purpose |
|----------+---------|
| =rgconf_abi_version(void)= | Returns packed ABI version (=0x000200=). |
| =rgconf_last_error(void)= | Returns thread-local error string from the last failing call. |
| =rgconf_free(char *ptr)= | Frees any heap string returned via =*out_text= (=NULL= safe). |
| =rgconf_resolve_ini(profile, text, path, out_text)= | Resolves INI into ~key=value~ text lines. |
| =rgconf_resolve_ini_fields_json(profile, text, path, out_text)= | Resolves INI into a flat canonical JSON object. |
| =rgconf_resolve_ini_detailed_json(profile, text, path, out_text)= | Resolves INI into a detailed JSON envelope with provenance per field. |
| =rgconf_resolve_toml(profile, text, path, out_text)= | Resolves TOML into ~key=value~ text lines. |
| =rgconf_resolve_toml_fields_json(profile, text, path, out_text)= | Resolves TOML into a flat canonical JSON object. |
| =rgconf_resolve_toml_detailed_json(profile, text, path, out_text)= | Resolves TOML into a detailed JSON envelope with provenance. |
| =rgconf_resolve_toml_with_cli_json(profile, toml, path, argc, argv, out_text)= | Layers CLI flag overrides on top of TOML into a detailed JSON envelope. |
| =rgconf_resolve_json_fields_json(profile, text, path, out_text)= | Resolves JSON into a flat canonical JSON object. |
| =rgconf_catalog_json(out_text)= | Exports the schema-derived 1,803-parameter catalog as JSON. |
| =rgconf_profile_defaults_json(profile, out_text)= | Exports resolved defaults for a named compatibility profile as JSON. |
| =rgconf_resolve_lineb_sections_json(profile, text, path, out_text)= | Resolves sectioned eOn JSON for LI-NEB, ignoring unrelated host fields. |
| =rgconf_resolve_lineb_ini_fields_json(profile, text, path, out_text)= | Resolves scoped LI-NEB fields from a host INI file. |
| =rgconf_apply_edit(profile, key, value, checkpoint, out_text)= | Applies one runtime edit (~checkpoint=0~ live, =1= checkpoint restart). |

* Python module API (rgconf)

=python/rgconf/__init__.py= prefers the compiled PyO3 extension
(=rgconf._core=) and falls back transparently to =librgconf_c_abi= via
=ctypes=. =__all__= exports 15 names. Detailed and catalog helpers parse
JSON from =rgconf._core= (or the matching C ABI entry point):

- =resolve_ini_detailed= -> =resolve_ini_detailed_json= / =rgconf_resolve_ini_detailed_json=
- =resolve_toml_detailed= -> =resolve_toml_detailed_json= / =rgconf_resolve_toml_detailed_json=
- =resolve_toml_with_cli= -> =resolve_toml_with_cli_json(profile, text, argv, path)= / =rgconf_resolve_toml_with_cli_json(profile, toml, path, argc, argv, out_text)= (Python takes =argv= before =path=)
- =resolve_lineb_ini_fields= -> =resolve_lineb_ini_fields_json= / =rgconf_resolve_lineb_ini_fields_json=
- =catalog= -> =catalog_json= / =rgconf_catalog_json=

=rgconf_resolve_lineb_sections_json= and =rgconf_apply_edit= stay on the C ABI.

- =abi_version() -> int=
- ~resolve_ini(profile, text, path="stdin.ini") -> str~
- ~resolve_ini_fields(profile, text, path="stdin.ini") -> dict~
- ~resolve_ini_detailed(profile, text, path="stdin.ini") -> dict~
- ~resolve_toml(profile, text, path="stdin.toml") -> str~
- ~resolve_toml_fields(profile, text, path="stdin.toml") -> dict~
- ~resolve_toml_detailed(profile, text, path="stdin.toml") -> dict~
- ~resolve_toml_with_cli(profile, text, argv, path="stdin.toml") -> dict~
- ~resolve_json_fields(profile, text, path="stdin.json") -> dict~
- ~resolve_lineb_ini_fields(profile, text, path="stdin.ini") -> dict~
- =catalog() -> dict=
- =profile_defaults(profile) -> dict=
- =cite(key) -> None=
- ~get_citations(include_always=True) -> list~
- ~write_bibtex(path, include_always=True) -> Path~

* Domain-specific notes

** Fixed-energy LI-NEB

The =lineb= job reads =lineb.*= parameters from =[Lineb]=. Energies use eV,
force tolerances (=opt_tol=, =perp_tol=) use =sqrt(eV)= (default =0.001=), and
=endpoint_kappa= uses =1 / sqrt(eV)= (=0= selects gradient-normalized
=endpoint_scale=). Booleans (=endpoint_convergence=, =linear_seed=,
=projected_verlet=, =interpolated_force_clock=, =interpolated_hessian=,
=molecular=, =adjacent_alignment=) all default to =false=. v0.6.0 adds
=LinebConfig.images= / =LinebPatch.images= (@25), read from INI =[Lineb] images=.

** eOn server and host sections

=akmc=, =coarseGraining=, =amsel=, and =eonLegacy= (=eon.capnp=) mirror the
sections of =eon/config.yaml= (=[AKMC]=, =[Coarse Graining]=, =[amsel]=,
=[Paths]=, =[Communicator]=, =[Distributed Replica]=, =[AMS]=, =[AMS_ENV]=,
=[AMS_IO]=, =[ASE_POT]=, =[ASE_NWCHEM]=, =[ASE_ORCA]=, =[SocketNWChemPot]=).
v0.6.0 adds the =[SocketNWChemPot] unix_socket_path= alias in =eon.capnp=.
=akmc.thermallyAccessibleWindow= and =akmc.thermallyAccessibleBuffer= are
multiples of kT (not energies). =akmc.confidenceScheme= defaults to =old= and
=akmc.maxKmcSteps= defaults to =0= (unbounded). Free-text eOn scheme selectors
(=confidenceScheme=, =superbasinScheme=, =amsel.onError=,
=amsel.stateConfidence=, =amsel.displacement=, =amsel.activeAtoms=) pass
through for eOn's own validation.

** Gaussian-process potential

~arm = gpr~ of =[potential]= takes one of two forms:

| Form | Set | Fields |
|------+-----+--------|
| Learning surrogate | =potential.gpr.oracle.*= | =sigmaLoFactor=, =sigmaHiFactor=, =certifyBelowForce=, =refitTrainingRevisions=, =enginePath= |
| Fixed model, restored | =potential.gpr.model.modelPath= | =libraryPath=, =posteriorSolver=, =jitterVariance=, =answerOutsideSupport=, =predictVariance= |
| Fixed model, fitted once | =potential.gpr.model.trainingPath= | the fields of a restored model, and =process= to =useRigidNullDeflation= |

```toml
[potential]
arm = "gpr"

[potential.gpr.model]
trainingPath = "rows.npz"
priorMean = "zbl"
answerOutsideSupport = false
```

A field of another form is refused when its value differs from the default, so
no setting is dropped in silence. The resolver also refuses an arm without an
oracle or a model, =sigmaLoFactor= above =sigmaHiFactor=, a =studentT= process
with random features, rigid-motion deflation or the =marginalLikelihood=
objective, =studentTShape= and =studentTScale= for a =gaussian= process, and
=rffForceToleranceFraction= without ~rffFeatures = autoSelect~. The defaults
are those of =gpr_model_config_defaults()= in gpridge 1.5.

** gpridge TOML transforms

Under =gpridgeLegacyToml=, =rgconf= applies legacy boolean and sentinel
transforms defined on =SourceAlias.transform=: =bool_to_geometric_spring=,
=bool_to_path_init_idpp=, =bool_to_path_init_sidpp=,
=bool_to_torch_determinism=, and =negative_as_unset=, plus =[run]= precedence
over =[band]= when both declare shared iteration or force-tolerance keys.
v0.6.0 adds =bool_to_mmf_mode= (=[band.mmf] use_mmf=), =auto_as_unset=
(~[band] convergence_force_norm = "auto"~), and normalization of gpridge
legacy TOML enum tokens.

# explanation/architecture.org

## Architecture and single source of truth


=rgconf= consolidates configuration schemas, legacy format resolution, unit
conversion, and cryptographic run provenance across the 13-repository
OmniPotentRPC and TheochemUI ecosystem into one versioned Cap'n Proto and Rust
artifact.



* Why one Cap'n Proto schema instead of per-repo configs

Atomistic simulation workflows chain multiple binaries in one run: a host
driver (=eOn= or =gpridge=), structural descriptors (=rgdesc=), local and
saddle optimizers (=rgmin=, =rgsaddle=), flux/rate calculators (=rgflux=), and
an out-of-process potential server (=rgpot= plus C/C++ shims =cpmdc=,
=lammpc=, =nwchemc=, =orcac=, =qmcpackc=).

When each repository defines its own INI/TOML parser and copy of the schema,
three classes of bugs appear silently:

1. *Default drift*: one component defaults to =maxAtomL2= while another uses
   =l2Euclidean=, or one rounds =0.001 Ha/Bohr= to =0.0514221 eV/Angstrom=
   while another computes from CODATA 2018 constants.
2. *Duplicate ownership*: multiple structs declare independent copies of
   =refine=, =thermostat=, or =potential.kind=, creating contradictory states.
3. *Unverifiable provenance*: a scientific artifact cannot prove which layer
   supplied a tolerance or whether a parameter changed mid-run.

=rgconf= eliminates all three by making =crates/rgconf-core/schema/*.capnp=
the sole schema definition and enforcing three structural invariants on
=RgConf=:

- *No top-level refine*: minimization handoff lives in =optimizer.handoff=,
  band refinement in =band.refine=, and saddle refinement in
  =saddleSearch.refine=.
- *No top-level thermostat*: molecular dynamics owns =dynamics.thermostat=,
  and flux methods (=ffs=, =ohTst=, =pafi=, =bennettChandler=) hold
  =ThermostatPatch= overrides that inherit =dynamics.thermostat= when unset.
- *No redundant potential kind*: the active union arm on
  =Pot.PotentialConfig= is the sole authority for the potential backend.


* Cargo-free Meson consumption for C, C++, and Fortran engines

Potential engine shims (=rgpot=, =cpmdc=, =lammpc=, =nwchemc=, =orcac=,
=qmcpackc=) are pure C/C++ Meson projects that compile Cap'n Proto wire types
with =capnp= / =c-capnproto= and must not pull Rust or Cargo into HPC cluster
builds.

=rgconf/meson.build= exposes a boolean option =schema_only= (=meson.options=).
When a consumer wraps =rgconf= with ~default_options: ['schema_only=true']~,
Meson registers =rgconf-schema= (exporting =schemadir=, =potential_schema=,
=common_schema=, =gpridge_schema=, and =eon_schema=) and installs all 15
=.capnp= files without searching for =cargo= or =rustc=.

Consumers that also want runtime INI/TOML/JSON resolution (=gpridge=, =eOn=)
leave ~schema_only=false~ and link against =rgconf= (=include/rgconf.h= +
=librgconf_c_abi.so=/=.dylib=, C ABI 0.2.0).


* Presence-aware Cap'n Proto patch overlays vs full snapshots

A common pitfall when sharing a global schema across Rust solver crates
(=rgmin=, =rgsaddle=, =rgflux=) is overwriting crate-local defaults with
unrelated schema defaults.

Every configurable domain in =rgconf= therefore provides a paired =*Patch=
struct whose fields use Cap'n Proto union wrappers (=OptFloat64=, =OptUInt32=,
=OptBool=, =OptText=, and typed enum wrappers):

```capnp
struct OptFloat64 {
  union {
    unset @0 :Void;
    value @1 :Float64;
  }
}
```

Because =unset= and =value= are mutually exclusive union arms, the invalid
state "not set, yet carrying a payload" is unrepresentable on the wire.
Downstream Rust crates enable ~rgconf = { version = "0.8", features = ["capnp-wire"] }~
and write a field onto their native config struct only when the patch arm is
=Value(...)= (gated behind Cargo feature =conf=).


* Consolidation of potentials-schema and eon-schema

Prior to v0.2.0--v0.4.0, =OmniPotentRPC/potentials-schema= and =eon-schema=
existed as separate repositories with manual diffs across consumers:

- =potential.capnp= (=@0xbd1f89fa17369103=, protocol minor 9) absorbed
  =potentials-schema= completely, keeping all wire ordinals intact while
  adding ORCA, QMCPACK, periodic capability classification, and EAM tables.
- =eon.capnp= (=@0x9e0a4c71d28f5b31=, =RgConf.eonLegacy= @46) plus catalog
  =SourceAlias= annotations absorbed =eon-schema= without leaking eOn host
  plumbing into core physics structs.
- =descriptor.capnp= (=@0x9c4e7f2a8b1d3051=) and =gpridge.capnp=
  (=@0xdb9dd5c47d0cf5a1=) remain clean companion schemas beside =RgConf=.

* RFC 9162 transparency log integration

=ProvenanceLog= builds deterministic records, then delegates hashing and
Merkle-tree storage directly to =rfc9162::leaf_hash= and =rfc9162_log::Store=.
=rgconf= never reimplements cryptographic hashing. An entry of the log has one
of three forms:

| Form | Content |
|------+---------|
| =rgconf-leaf/v2= | Kind, key, and the fields of a resolved parameter, CycloneDX SBOM purls, an archive digest or a live =ParamEdit=. |
| =rgconf-leaf/v3= | Kind, key, the type of a Cap'n Proto message, and the message in its canonical form. |
| =rgconf-blob/v1= | Kind and key of a record that is longer than an entry can be, with its SHA-256 and its length. |

A log has one writer from open to drop (=ProvenanceLog::on=), or several that
have it for one change at a time (=ProvenanceLog::shared=, see
:doc:`/tutorials/getting-started-rust`).

With the feature =capnp-wire=, =rgconf::archive= keeps the log of a whole run
on the disk and signs it (:doc:`/howto/archive-a-run`). With the
feature =steer=, the user of a program changes its parameters while it runs,
and the log has each change (:doc:`/howto/steer-a-run`).

What =rgconf= still needs from =rfc9162= is in
:doc:`/explanation/upstream`.

# explanation/precedence.org

## Precedence, mutability hooks, and environment rules


Every parameter passes through a single deterministic fold from lowest to
highest layer. Higher layers override lower layers; contradictions within
the same layer are rejected immediately unless a compatibility profile defines
an explicit legacy precedence rule.

* Eight precedence layers (ConfigLayer)

| Ordinal | =ConfigLayer= variant | Source |
|---------+-----------------------+--------|
| @0 | =schemaDefault= | Literal default value declared in =*.capnp=. |
| @1 | =compatibilityProfile= | Profile defaults and derived-from-unset formulas (=eonLegacyIni=, =gpridgePaper=, etc.). |
| @2 | =userGlobalToml= | User-level configuration file (for example =~/.config/rgconf/config.toml=). |
| @3 | =projectToml= | Project- or workspace-level configuration file. |
| @4 | =jobConfigFile= | Per-job INI, TOML, or JSON input file. |
| @5 | =environmentVar= | =RGCONF_*= process environment variables. |
| @6 | =cliFlag= | Command-line overrides (=386= registered CLI flags). |
| @7 | =liveRuntimeEdit= | Change while the program runs, via =apply_change=, =apply_edit=, =rgconf_apply_edit=, or a request through its socket. |

* Seven provenance statuses (ValueStatus)

Each =ResolvedField= carries one =ValueStatus= explaining how its final value
was produced:

| =ValueStatus= | Meaning |
|---------------+---------|
| =defaultValue= | Unchanged Cap'n Proto literal default at =schemaDefault=. |
| =profileDefault= | Materialized by the active =CompatibilityProfile= at =compatibilityProfile=. |
| =derivedFromUnset= | Computed from another resolved field (for example =zoom.triggerForce= or =ewKMin=) because the caller left it unset. |
| =explicitlySet= | Supplied by exactly one user layer (=userGlobalToml= through =cliFlag=). |
| =layeredOverride= | Supplied by multiple user layers; the highest layer won and earlier origins stay recorded in =history=. |
| =deprecatedAlias= | Winning assignment arrived through a deprecated legacy alias (such as =ci_stability_count= or =use_prune=). |
| =mutatedMidRun= | Updated after initial resolution through =apply_change= or =apply_edit= at =liveRuntimeEdit=. |

* Same-layer conflict detection

Two aliases in the *same* =ConfigLayer= that map to the same canonical key:

- *Equal normalized values*: accepted, retaining both origins in =history=.
- *Different normalized values*: rejected with an error naming both keys and
  values, preventing silent last-write-wins bugs inside a single file.
- *Explicit legacy exceptions* (=gpridgeLegacyToml= only):
  - =[run]= wins over =[band]= for =max_iterations= and =force_tol=.
  - =sidpp= wins over =idpp= for =band.pathInit.method=.

* Runtime mutability tiers and EditAction hooks

Each schema field carries a =$Common.mutability(...)= tier enforced by
=apply_change= and =apply_edit=:

| =MutabilityTier= | Live edit (every other =EditOrigin=, such as =LiveCall= and =RpcControl=) | Checkpoint restart (=EditOrigin::CheckpointRestart=) |
|------------------+---------------------------------------------------------------------------+------------------------------------------------------|
| =mutableLive= | Allowed; returns =[EditAction::None]=. | Allowed. |
| =betweenStepsWithHook= | Allowed; returns deterministic =EditAction= hooks for the solver step boundary. | Allowed. |
| =restartOnly= | Rejected with an error. | Allowed. |

A new value has to pass the type and range checks of a value in a file, and
the rules between parameters hold afterwards. =apply_change= changes several
parameters together, or none of them. It returns every parameter that has
another value afterwards, so also one that follows from an assigned one by a
formula. =apply_edit= changes one parameter and returns that one only.

=rgconf::steer= takes such changes from outside the program, and gives them to
it at a step boundary (:doc:`/howto/steer-a-run`).

When a =betweenStepsWithHook= parameter changes, the exact transition actions
follow from the canonical key:

| Canonical key pattern | Emitted =EditAction= hooks |
|-----------------------+----------------------------|
| Contains =optimizer.method= or =lbfgs= | =resetLbfgsHistory= |
| Contains =preconditioner= or =neighbor= | =rebuildPreconditioner= |
| Contains =spring=, =tangent=, =projection=, =climbing=, or ends with =forceNorm= | =recomputeClimbingImage= |
| Ends with =imageCount= or contains =zoom= | =redistributeBandImages= |
| Contains =thermostat= | =reinitializeThermostatRng= |
| Starts with =potential.= | =reopenPotential=, =clearForceCache=, =resetLbfgsAfterPotential= |
| Contains =dimer= or =estimator= | =reseedDimerRotation= |
| Contains =cell= or =solidState= | =clearEndpointCache=, =resetLbfgsAfterCell= |
| Any other =betweenStepsWithHook= key | =none= |

* Environment variable naming

Environment variables use the prefix =RGCONF_= followed by the canonical key
with dots replaced by underscores and camelCase boundaries split before each
uppercase letter following a lowercase letter:

- =band.imageCount= -> =RGCONF_BAND_IMAGE_COUNT= (total image count, including
  both endpoints; by contrast, CLI =--images= and INI =[Nudged Elastic Band] images=
  supply the *intermediate* count and add two).
- =optimizer.convergence.forceToleranceEvPerAngstrom= ->
  =RGCONF_OPTIMIZER_CONVERGENCE_FORCE_TOLERANCE_EV_PER_ANGSTROM=.

# explanation/upstream.org

## Upstream gaps and design notes


=rgconf= keeps its cryptographic and wire boundaries explicit rather than
hiding missing upstream features behind ad-hoc shims.

* What rfc9162 does not have yet

The constant =rgconf::UPSTREAM_PATCHES= lists what =rgconf= needs from
=stackhands/rfc9162= and release 0.15.0 does not have:

| Upstream symbol | Missing capability |
|-----------------+--------------------|
| =rfc9162-c-abi= and =rfc9162-py= | C and Python bindings for the transparency log belong in the =rfc9162= repository rather than duplicating a second copy inside =rgconf=. |

* What rgconf does on top of rfc9162

RFC 9162 hashes the bytes of an entry and leaves open what they mean. What an
entry of =rgconf= means is decided in =rgconf=:

- *Canonical form of a message*: one Cap'n Proto message can have many byte
  strings. =rgconf::canonical= gives the one that the encoding specification of
  Cap'n Proto picks, and =ProvenanceLog::append_message= logs it
  (=CanonicalLeaf=). The tests compare the bytes with
  =capnp convert binary:canonical=.
- *Records of any length*: an entry has at most 65,535 bytes. =ProvenanceLog=
  stores a longer record under its SHA-256 next to the log. The entry then has
  the hash, the length, the kind and the key of the record (=BlobAppend=), and
  =ProvenanceLog::record= checks the record against it.
- *Archive of a run*: =rgconf::archive= keeps the log of a run on the disk and
  signs it. See :doc:`/howto/archive-a-run`.

* Schema design notes

- *Layer vs status separation*: =ConfigLayer= ordinals stop at
  =liveRuntimeEdit= (@7). =derivedFromUnset= is a =ValueStatus=, not a layer.
  Any legacy parameter map note that calls a fallback or derived rule a layer
  reflects the pre-schema design text rather than the schema.
- *Legacy presence fields* on =OciNebRefinePatch=: =OciNebRefinePatch= retains
  =hasMaxSteps=, =hasMaxPhases=, and =hasMaxInnerIterations= beside its counts
  to preserve wire ordinals established before =Opt*= unions were standardized
  across the rest of the schema.
- *Derived literals vs formulas*: the schema file carries numeric literals
  =0.5= on =band.zoom.triggerForceEvPerAngstrom= and =0.972= on
  =band.spring.ewKMinEvPerAngstrom2=. When the user leaves those fields unset,
  the resolver computes =10 * forceTolerance= and =0.1 * springConstant=
  instead of returning the raw schema literals.
- *Deprecated gpridge aliases*: =ci_stability_count= and =use_prune= live in
  =GpridgeDeprecated= so older gpridge job files load with
  =ValueStatus::DeprecatedAlias= instead of failing parsing.
- *Namespaced extensions*: =RgConf.extensions= (@39) and
  =RgConfPatch.extensions= (@24) store =ext.<namespace>.<name>= entries that
  no compiled companion schema declares.

# stats.org

## Usage & Adoption Statistics


Public, aggregate adoption and distribution metrics for ~rgconf~ are refreshed automatically each week from public registry and scholarly APIs.
Machine-readable snapshot (including longitudinal history): [[https://rgconf.rgoswami.me/_static/stats.json][stats.json]].


* Package Registries & Releases

| Channel | Package / Artifact | Latest | Total Downloads | Recent / Notes |
|---------+--------------------+--------+-----------------+----------------|
| [[https://crates.io/crates/rgconf][crates.io]] | =rgconf= | =0.6.0= | 1,844 | 1,844 (90d), 6 versions |
| [[https://crates.io/crates/rgconf-cli][crates.io]] | =rgconf-cli= | =0.6.0= | 16 | 16 (90d), 6 versions |
| [[https://crates.io/crates/rgconf-c-abi][crates.io]] | =rgconf-c-abi= | =0.6.0= | 18 | 18 (90d), 6 versions |
| [[https://pypi.org/project/rgconf/][PyPI]] | =rgconf= | =0.6.0= | 6,198 | 6,198 (30d), 6 releases |
| [[https://github.com/OmniPotentRPC/rgconf/releases][GitHub Releases]] | =Release assets & installers= | =v0.3.0= | 0 | 2 tagged releases |

* Documentation Traffic

Documentation pages on =rgconf.rgoswami.me= use cookieless, privacy-respecting [[https://antics.turtletech.us/][Antics]] analytics. View the live read-only public dashboard: [[https://antics.turtletech.us/share/5ac462bf-08f2-4287-a936-c76936fe96a6][Antics public dashboard]].

| Metric (30d snapshot) | Count |
|---+---|
| Visitor-days | 65 |
| Pageviews | 179 |

| Top Documentation Pages | Visitor-days | Pageviews |
|---+---+---|
| =Crawler= | 33 | 133 |
| =/= | 21 | 44 |
| =/home.html= | 1 | 2 |

* Updating These Statistics

This page and =docs/source/_static/stats.json= are regenerated automatically each week by =.github/workflows/update_stats.yml= using =TurtleTech-ehf/meerkat=.
Last updated: *2026-12-21T14:04:45Z*.

# changelog.org

## Changelog


All notable releases of =rgconf= (=rgconf=, =rgconf-cli=, =rgconf-c-abi=, and
the Python package =rgconf=).

An entry that begins with *Breaking* can need a change in a program or in a
configuration file. =CHANGELOG.md= has the full text of each entry.

* 0.8.0 (2026-12-23)

** Added

- =ProvenanceLog::shared= opens a log as one of several writers, in one process
  or in many, and =SharedAppend::append_shared= appends to it (see
  :doc:`/tutorials/getting-started-rust`).

** Changed

- *Breaking:* =rfc9162= 0.15.0 instead of 0.14.5. A program that gives
  =ProvenanceLog= a store, or signs a checkpoint, needs the same version.

** Removed

- *Breaking:* =Error::UpstreamPatch=, which no call returns any more.

* 0.7.0 (2026-12-23)

** Added

- =rgconf::steer=, with the feature =steer=, lets the user of a run look at the
  parameters of the running program, change them, pause it and have a checkpoint
  written, through the Unix socket =serve.controlUnixSocket= (see
  :doc:`/howto/steer-a-run`).
- =rgconf::archive=, with the feature =capnp-wire=, records the parameters, the
  software, the input files and every change of a run in one signed log, and
  checks such an archive (see :doc:`/howto/archive-a-run`).
- =rgconf archive verify=, =rgconf archive hydrate= and =rgconf steer=, with the
  features =archive= and =steer= of =rgconf-cli=.
- =rgconf::apply_change= changes several parameters together, or none of them.
- =rgconf::wire= writes a resolution as an =RgConf= message, reads such a
  message, and takes an =RgConfPatch= apart into assignments.
- =rgconf::canonical= gives the canonical form of a Cap'n Proto message, and
  =ProvenanceLog::append_message= logs a message in that form.
- =ProvenanceLog= takes records of any length, continues a log in a directory or
  a pack file (=ProvenanceLog::on=), and signs it (=ProvenanceLog::checkpoint=).
- =GprParams.model= (=@6=) selects a fixed Gaussian-process model for the =gpr=
  arm of the potential. The potentials protocol minor is 8.
- =RgConfPatch.assignments= sets any parameter by its canonical key.
- 84 more keys of the eOn INI file, half of them in =[Basin Hopping]=,
  =[Saddle Search]= and =[Prefactor]=.
- =rgconf resolve=, =rgconf validate= and =rgconf explain= read standard input
  when the path is a hyphen.

** Changed

- *Breaking:* =ResolvedField= has the field =layers=, =ParamSpec= the field
  =unset_by_default=, and =EditOrigin= ten more members and the attribute
  =non_exhaustive=.
- *Breaking:* =apply_edit= and =rgconf_apply_edit= check the type and the range
  of a value as the loader of a file does.
- *Breaking:* =serve.controlPort= has to stay 0, and =serve.controlUnixSocket=
  has to be an absolute path.
- *Breaking:* The resolver refuses the =gpr= arm of =[potential]= without
  =oracle= or =model=, with both of them, and with a field that the chosen form
  does not read.
- *Breaking:* In an INI file an unquoted =#= or =;= starts a comment behind a
  value too. Sections and keys match without regard to case.
- *Breaking:* An entry of =ProvenanceLog= has the frame =rgconf-leaf/v2=, so the
  same configuration has another root than with 0.6.0.
- *Breaking:* =rgconf_apply_edit= takes only 0 or 1 for =checkpoint=, and a C
  function that fails stores =NULL= in =out_text=.
- *Breaking:* The Python functions raise =ValueError= for an input that is
  refused, also without the compiled module.
- =rfc9162= 0.14.5 instead of 0.11.0.

** Removed

- *Breaking:* =MissingCapnpCanonicalization=, which only returned an error.

** Fixed

- The 180 parameters of =pafi=, =bennettChandler=, =ohTst= and =hyperplaneTi=
  are in the catalog, so that a configuration file can set them.
- =Resolver::merge_env= reads the documented names, such as
  =RGCONF_BAND_IMAGE_COUNT=.
- An optional parameter that is unset is not held to its bounds.
- A key of the INI section =[Refine]= no longer replaces the value of a higher
  layer.
- An edit computes the parameters that follow from the edited one again, and an
  edit that is refused leaves every parameter as it was.
- A string in a TOML or JSON file keeps its text.
- =RgConf::from_resolution= refuses a number that it cannot store as it is.
- A comment behind a field in a schema file is the text of that field.
- The reader of CycloneDX files takes nested components.
- The Meson build works on Windows and macOS, and =rgconf.pc= serves a static
  link.

** Security

- The value of a secret is =redacted= in the entries of the provenance log, in
  the output of =rgconf resolve= and =rgconf explain=, and in error messages.
  These places had it in plain text.
- A name in camel case, such as =ext.acme.apiKey=, names a secret too.

* 0.6.0 (2026-12-18)

** Added

- Appended =[GPR Dimer]= INI aliases and fields (=@28..@37=: =rotationOptMethod=, =translationOptMethod=, =ratioAtLimit=, =nogpInitialRotations=, =hasManyIterations=, =relaxationConvergedAngleRad=, =esDistMetric=, =esThreshold=, =usePrune=, =scgLambdaInit=) on =GprDimerConfig=/=GprDimerPatch= in =minmode.capnp= and =[GPR Dimer]= INI aliases on =GpConfig= in =surrogate.capnp=, scoped strictly to =saddleSearch.gprDimer.gp.*=.
- Appended =LinebConfig.images= / =LinebPatch.images= (=@25=, INI =[Lineb] images=) in =dynamics.capnp= and added =[SocketNWChemPot] unix_socket_path= alias in =eon.capnp=.
- Added native =bool_to_mmf_mode= (=[band.mmf] use_mmf=), =auto_as_unset= (~[band] convergence_force_norm = "auto"~), and gpridge legacy TOML enum tokens in =value.rs= so =gpr_optim= drops its legacy token-rewrite layer.

* 0.5.0 (2026-12-18)

** Added

- Wired Meerkat runtime citation registries from =citations.toml= into Rust (=rgconf::citations=), Python (=rgconf.cite=, =rgconf.get_citations=, =rgconf.write_bibtex=), and the CLI (=rgconf cite --bibtex=, =rgconf cite --list=, =--no-cite=, and =RGCONF_NO_CITE= / =RG_NO_CITE= / =NO_CITE= opt-outs), recording =rgconf_software= and =rfc9162_ct= on =explain= and =--provenance-out=.
- Added Meerkat public adoption statistics (=meerkat.toml=, =docs/orgmode/stats.org=, =docs/source/_static/stats.json=, weekly =update_stats.yml= workflow), Snapper semantic line-break toggle (=sembr.js= + =.snapperrc.toml=), Antics error reporting (~data-errors="true"~), local footer badges, and the 15-site ecosystem navigation menu.

* 0.4.1 (2026-12-17)

** Fixed

- Preserved literal INI text tokens for string fields so numeric-looking paths or identifiers such as =0005= and text values such as =yes= are not coerced before storage.
- Defaulted =potential.plugin.pluginName= to =nwchemc= when an eOn legacy INI selects the plugin potential arm without naming an engine; explicit plugin names still take precedence.

* 0.4.0 (2026-12-17)

** Added

- Added =crates/rgconf-core/schema/eon.capnp= companion schema
  (=EonLegacyConfig=: =Paths=, =Communicator=, =DistributedReplica=, =AMS=,
  =ASE=, =SocketNWChemPot=, =MpiLayout=) wired into =RgConf.eonLegacy= (@46)
  and =capnp-wire=.
- Wired =gpridge.capnp= into =capnp-wire=, Meson install, and =rgconf-schema=
  dependency variables, with additive fields for =VibrationalStencil=,
  =GpridgeRunConfig.gpInit=, =LbfgsConfig.newtonAgreement=, =GpConfig=
  SCG/Adam/prior controls, =UncertaintyConfig.stablePosteriorVariance=,
  =LinearAlgebraConfig.cutlassPluginPath=, =PluginPotentialParams.paramsPath=,
  =EamTableParams= (=eamTable= @33), =PathInitConfig= geodesic fields,
  =FfsConfig= Rust fields, and =LammpcMdPatch= (potentials protocol minor 7).
- Added complete TOML, INI, and CLI alias coverage for all 130 =gpridge=
  =option_surfaces.toml= keys and eOn L0/server sections, with
  =gpridgeLegacyToml= and =eonLegacyIni= transforms
  (=bool_to_geometric_spring=, =bool_to_path_init_idpp=,
  =bool_to_path_init_sidpp=, =bool_to_torch_determinism=,
  =negative_as_unset=, =[run]= dual-home override semantics).
- Bumped C ABI to minor =0.2.0= (=include/rgconf.h=) and updated Python
  bindings (=rgconf._core= + =ctypes= fallback) with
  =rgconf_resolve_ini_detailed_json=, =rgconf_resolve_toml=,
  =rgconf_resolve_toml_fields_json=, =rgconf_resolve_toml_detailed_json=,
  =rgconf_resolve_toml_with_cli_json=, =rgconf_resolve_json_fields_json=,
  =rgconf_catalog_json=, and =rgconf_profile_defaults_json=.
- Added Meson =schema_only= option (=meson.options=) and =rgconf-schema= /
  =rgconf= dependency overrides so C/C++/Fortran consumers wrap =rgconf=
  schemas without invoking Cargo.

** Changed

- =AkmcConfig=, =CoarseGrainingConfig= and =AmselConfig= hold the keys of the
  eOn =[AKMC]=, =[Coarse Graining]= and =[amsel]= sections with the defaults of
  eOn. =akmc.confidenceScheme= defaults to =old= (was =new=) and
  =akmc.maxKmcSteps= to 0 (was 100). =akmc.thermallyAccessibleWindowEv= is now
  =akmc.thermallyAccessibleWindow=, a multiple of kT and not an energy.

** Removed

- =akmc.maxEnersEv=, the six 0.1.0 keys of =coarseGraining= and the four 0.1.0
  keys of =amsel=, which correspond to no eOn key. Their ordinals stay as =Void=
  members.

** Fixed

- The default of =dynamics.boltzmannConstantEvPerK= is 8.617333262145177e-5
  eV/K, from the exact SI values. It was 8.617333262e-5.
- Set SONAME and =install_name= on =librgconf_c_abi= cdylib outputs in Meson
  builds.

* 0.3.0 (2026-12-14)

** Added

- Added =crates/rgconf-core/schema/descriptor.capnp= companion schema
  (=RgDescConfig=, =DescriptorConfig=, =SoapParams=, =AceParams=,
  =PairParams=, =SteinhardtParams=, =PullbackParams=, and patch structs) with
  INI/TOML aliases for eOn =[SOAP NEB]=, =amsel=, =anneal=, and =gpridge=.
- Appended =BandMetricConfig= and =BandMetricPatch= at ordinal 16 on
  =BandConfig= and =BandPatch= in =band.capnp= for descriptor-space Riemannian
  NEB.
- Added optional =capnp-wire= Cargo feature compiling bundled schemas into
  typed Rust wire modules.
- Meson install now installs all =.capnp= schemas to
  =${datadir}/rgconf/schema= and exports =schemadir= in =rgconf.pc=.
- Added =Capabilities.periodic= (=PeriodicSupport= @21, default =unknown=) in
  =potential.capnp= (protocol minor 6).

* 0.2.1 (2026-12-04)

** Fixed

- Resolved =[Potential] potential= aliases =morse_pt= -> =morse= and
  =ext_pot= -> =external= in the eOn INI reader on that key only.

* 0.2.0 (2026-12-03)

** Added

- Added =ewEnergyReference= (=higherEndpoint= / =lowerEndpoint=) on band
  spring config.
- Extended fixed-energy LI-NEB with interpolated force clock, path-image
  Hessians, and adjacent-image molecular alignment.
- Advanced =potential.capnp= through protocol minors 3, 4, and 5: neighbor
  operations and shell/binning metadata, =PotentialConfig.orca= (@31),
  =PotentialConfig.qmcpack= (@32), and stochastic energy uncertainty fields.
- Added =PathInitMethod.geodesic= and sequential IDPP growth rules.
- Added =rate.capnp= for =rgflux= (=PafiConfig=, =BennettChandlerConfig=,
  =OhTstConfig=, =HyperplaneTiConfig=, and patch structs).

** Changed

- Consolidated =potentials-schema= into =potential.capnp=, moving 7 =rgconf=
  0.1.0 ordinals to open slots (see :doc:`/howto/deprecation`).

** Removed

- Retired flat rate structs from =dynamics.capnp= as =Void= ordinals on
  =RgConf= and =RgConfPatch=.

* 0.1.0 (2026-11-20)

- Initial release of the Rust resolver, Cap'n Proto schemas, C11 ABI 0.1.0,
  PyO3 Python bindings (including CPython 3.14), fixed-energy LI-NEB job
  support, and upstream-pinned source parameter map.

# citation.org

## Citation and license


=rgconf= is released under the MIT license. Machine-readable citation and
software metadata live in =CITATION.cff= and =codemeta.json= at the root of
the repository.

* BibTeX

```bibtex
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
```

=rgconf cite --bibtex= prints this =goswami_rgconf_2026= entry and the
=rfc9162_ct= entry stored in =citations.toml=.

* Packages and repositories

| Surface | Distribution |
|---------+--------------|
| Source repository | =https://github.com/OmniPotentRPC/rgconf= |
| Documentation | =https://rgconf.rgoswami.me/= |
| Rust crates | =rgconf=, =rgconf-cli=, =rgconf-c-abi= on crates.io |
| Python package | =rgconf= on PyPI |
| Research software catalog | =https://research.rgoswami.me/software/= |

* Runtime registry

Method-aware citations are declared in =citations.toml= at the repository
root. The Rust CLI and the Python package both load that registry. Every
resolution records =rgconf_software=. =explain= and =--provenance-out=
also record =rfc9162_ct= (RFC 9162). Repeated use of the same key is
stored once.

Print BibTeX for the recorded works:

```sh
rgconf cite --bibtex
```

List the same works:

```sh
rgconf cite --list
```

The CLI writes a short citation notice to stderr after a successful run
and leaves stdout unchanged. Hide that notice with =--no-cite=, or with
=RGCONF_NO_CITE=1=, =RG_NO_CITE=1=, or =NO_CITE=1=.

From Python, =rgconf.cite=, =rgconf.get_citations=, and
=rgconf.write_bibtex= expose the same registry. =RGCONF_NO_CITE=1=
suppresses the process-exit notice.

# reference/source-parameter-map.rst

Imported source parameter map
=============================

Generated from ``generated/parameter_map.tsv``. Each entry records the
source declaration, type, default, and source section. A blank default
means the source declaration has no default. Units remain those stated
by the named source API when the source map has no unit annotation.
Entries that carry a mapping name the rgconf schema field (``unmapped``
when rgconf has none, ``abi`` for ABI bookkeeping) and the eOn option
(``none`` when eOn has no counterpart).

* ``eon:constants_t.kB`` -- ``double``, default ``8.6173324e-5``; ``include/eon/ParametersOptions.h:25``
* ``eon:constants_t.timeUnit`` -- ``double``, default ``10.1805055``; ``include/eon/ParametersOptions.h:26``
* ``eon:main_options_t.job`` -- ``JobType``, default ``JobType::Process_Search``; ``include/eon/ParametersOptions.h:31``; section Main
* ``eon:main_options_t.randomSeed`` -- ``long``, default ``-1``; ``include/eon/ParametersOptions.h:32``; section Main
* ``eon:main_options_t.temperature`` -- ``double``, default ``300.0``; ``include/eon/ParametersOptions.h:33``; section Main
* ``eon:main_options_t.quiet`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:34``; section Main
* ``eon:main_options_t.writeLog`` -- ``bool``, default ``true``; ``include/eon/ParametersOptions.h:35``; section Main
* ``eon:main_options_t.checkpoint`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:36``; section Main
* ``eon:main_options_t.iniFilename`` -- ``std::string``, default ``"config.ini"``; ``include/eon/ParametersOptions.h:37``; section Main
* ``eon:main_options_t.conFilename`` -- ``std::string``, default ``"pos.con"``; ``include/eon/ParametersOptions.h:38``; section Main
* ``eon:main_options_t.finiteDifference`` -- ``double``, default ``0.01``; ``include/eon/ParametersOptions.h:39``; section Main
* ``eon:main_options_t.maxForceCalls`` -- ``long``, default ``0``; ``include/eon/ParametersOptions.h:40``; section Main
* ``eon:main_options_t.removeNetForce`` -- ``bool``, default ``true``; ``include/eon/ParametersOptions.h:41``; section Main
* ``eon:main_options_t.parallel`` -- ``bool``, default ``true``; ``include/eon/ParametersOptions.h:42``; section Main
* ``eon:main_options_t.writeConForces`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:46``; section Main
* ``eon:potential_options_t.potential`` -- ``PotType``, default ``PotType::LJ``; ``include/eon/ParametersOptions.h:51``; section Potential
* ``eon:potential_options_t.MPIPollPeriod`` -- ``double``, default ``0.25``; ``include/eon/ParametersOptions.h:52``; section Potential
* ``eon:potential_options_t.LAMMPSLogging`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:53``; section Potential
* ``eon:potential_options_t.LAMMPSThreads`` -- ``int``, default ``0``; ``include/eon/ParametersOptions.h:54``; section Potential
* ``eon:potential_options_t.EMTRasmussen`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:55``; section Potential
* ``eon:potential_options_t.LogPotential`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:56``; section Potential
* ``eon:potential_options_t.thread_safe`` -- ``bool``, default ``true``; ``include/eon/ParametersOptions.h:59``; section Potential
* ``eon:potential_options_t.extPotPath`` -- ``std::string``, default ``"./ext_pot"``; ``include/eon/ParametersOptions.h:60``; section Potential
* ``eon:potential_options_t.MPIPotentialRank`` -- ``int``, default ``-1``; ``include/eon/ParametersOptions.h:63``; section Potential
* ``eon:potential_options_t.MPIClientComm`` -- ``std::uintptr_t``, default ``0``; ``include/eon/ParametersOptions.h:65``; section Potential
* ``eon:ams_options_t.engine`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:70``; section AMS
* ``eon:ams_options_t.forcefield`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:71``; section AMS
* ``eon:ams_options_t.model`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:72``; section AMS
* ``eon:ams_options_t.resources`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:73``; section AMS
* ``eon:ams_options_t.xc`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:74``; section AMS
* ``eon:ams_options_t.basis`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:75``; section AMS
* ``eon:env_t.amshome`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:77``; section AMS
* ``eon:env_t.scm_tmpdir`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:78``; section AMS
* ``eon:env_t.scmlicense`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:79``; section AMS
* ``eon:env_t.scm_pythondir`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:80``; section AMS
* ``eon:env_t.amsbin`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:81``; section AMS
* ``eon:env_t.amsresources`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:82``; section AMS
* ``eon:xtb_options_t.paramset`` -- ``std::string``, default ``"GFNFF"``; ``include/eon/ParametersOptions.h:88``; section XTBPot
* ``eon:xtb_options_t.elec_temperature`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:89``; section XTBPot
* ``eon:xtb_options_t.maxiter`` -- ``size_t``, default ``250``; ``include/eon/ParametersOptions.h:90``; section XTBPot
* ``eon:xtb_options_t.acc`` -- ``double``, default ``1.0``; ``include/eon/ParametersOptions.h:91``; section XTBPot
* ``eon:xtb_options_t.charge`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:92``; section XTBPot
* ``eon:xtb_options_t.uhf`` -- ``int``, default ``0``; ``include/eon/ParametersOptions.h:93``; section XTBPot
* ``eon:zbl_options_t.cut_inner`` -- ``double``, default ``2.0``; ``include/eon/ParametersOptions.h:98``; section ZBLPot
* ``eon:zbl_options_t.cut_global`` -- ``double``, default ``2.5``; ``include/eon/ParametersOptions.h:99``; section ZBLPot
* ``eon:dftd_options_t.functional`` -- ``std::string``, default ``"pbe"``; ``include/eon/ParametersOptions.h:104``; section D3Pot
* ``eon:dftd_options_t.atm`` -- ``bool``, default ``true``; ``include/eon/ParametersOptions.h:105``; section D3Pot
* ``eon:dftd_options_t.d3_damping`` -- ``std::string``, default ``"bj"``; ``include/eon/ParametersOptions.h:106``; section D3Pot
* ``eon:dftd_options_t.d4_charge`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:107``; section D3Pot
* ``eon:expr_options_t.expression`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:112``; section ExprPot
* ``eon:expr_options_t.terms`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:113``; section ExprPot
* ``eon:mopac_options_t.charge`` -- ``int``, default ``0``; ``include/eon/ParametersOptions.h:118``; section MOPACPot
* ``eon:mopac_options_t.spin`` -- ``int``, default ``0``; ``include/eon/ParametersOptions.h:119``; section MOPACPot
* ``eon:mopac_options_t.model`` -- ``int``, default ``4``; ``include/eon/ParametersOptions.h:120``; section MOPACPot
* ``eon:mopac_options_t.engine_path`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:121``; section MOPACPot
* ``eon:socket_nwchem_options_t.host`` -- ``std::string``, default ``"127.0.0.1"``; ``include/eon/ParametersOptions.h:126``; section SocketNWChemPot
* ``eon:socket_nwchem_options_t.port`` -- ``int``, default ``9999``; ``include/eon/ParametersOptions.h:127``; section SocketNWChemPot
* ``eon:socket_nwchem_options_t.mem_in_gb`` -- ``int``, default ``2``; ``include/eon/ParametersOptions.h:128``; section SocketNWChemPot
* ``eon:socket_nwchem_options_t.nwchem_settings`` -- ``std::string``, default ``"nwchem_settings.nwi"``; ``include/eon/ParametersOptions.h:129``; section SocketNWChemPot
* ``eon:socket_nwchem_options_t.unix_socket_path`` -- ``std::string``, default ``"eon_nwchem"``; ``include/eon/ParametersOptions.h:130``; section SocketNWChemPot
* ``eon:socket_nwchem_options_t.unix_socket_mode`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:131``; section SocketNWChemPot
* ``eon:socket_nwchem_options_t.make_template_input`` -- ``bool``, default ``true``; ``include/eon/ParametersOptions.h:132``; section SocketNWChemPot
* ``eon:rgpot_options_t.backend`` -- ``std::string``, default ``"nwchemc"``; ``include/eon/ParametersOptions.h:139``; section RgpotPot
* ``eon:rgpot_options_t.basis`` -- ``std::string``, default ``"sto-3g"``; ``include/eon/ParametersOptions.h:140``; section RgpotPot
* ``eon:rgpot_options_t.theory`` -- ``std::string``, default ``"scf"``; ``include/eon/ParametersOptions.h:141``; section RgpotPot
* ``eon:rgpot_options_t.scf_type`` -- ``std::string``, default ``"rhf"``; ``include/eon/ParametersOptions.h:142``; section RgpotPot
* ``eon:rgpot_options_t.functional`` -- ``std::string``, default ``"BLYP"``; ``include/eon/ParametersOptions.h:143``; section RgpotPot
* ``eon:rgpot_options_t.cutoff_ry`` -- ``double``, default ``70.0``; ``include/eon/ParametersOptions.h:146``; section cpmd
* ``eon:rgpot_options_t.charge`` -- ``int``, default ``0``; ``include/eon/ParametersOptions.h:147``; section cpmd
* ``eon:rgpot_options_t.multiplicity`` -- ``int``, default ``1``; ``include/eon/ParametersOptions.h:148``; section cpmd
* ``eon:rgpot_options_t.engine_path`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:149``; section cpmd
* ``eon:rgpot_options_t.engine_library`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:150``; section cpmd
* ``eon:rgpot_options_t.engine_root`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:151``; section cpmd
* ``eon:rgpot_options_t.title`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:152``; section cpmd
* ``eon:rgpot_options_t.memory_mb`` -- ``int``, default ``0``; ``include/eon/ParametersOptions.h:153``; section cpmd
* ``eon:rgpot_options_t.scratch_dir`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:154``; section cpmd
* ``eon:rgpot_options_t.input_block`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:157``; section cpmd
* ``eon:rgpot_options_t.permanent_dir`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:158``; section cpmd
* ``eon:rgpot_options_t.params_path`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:162``; section cpmd
* ``eon:rgpot_options_t.ranks_per_image`` -- ``int``, default ``0``; ``include/eon/ParametersOptions.h:166``; section cpmd
* ``eon:rgpot_options_t.model_path`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:168``; section cpmd
* ``eon:rgpot_options_t.device`` -- ``std::string``, default ``"cpu"``; ``include/eon/ParametersOptions.h:169``; section cpmd
* ``eon:rgpot_options_t.length_unit`` -- ``std::string``, default ``"angstrom"``; ``include/eon/ParametersOptions.h:170``; section cpmd
* ``eon:rgpot_options_t.extensions_directory`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:171``; section cpmd
* ``eon:rgpot_options_t.check_consistency`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:172``; section cpmd
* ``eon:rgpot_options_t.uncertainty_threshold`` -- ``double``, default ``-1.0``; ``include/eon/ParametersOptions.h:173``; section cpmd
* ``eon:rgpot_options_t.torch_determinism_strict`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:174``; section cpmd
* ``eon:rgpot_options_t.xtb_paramset`` -- ``std::string``, default ``"GFN2xTB"``; ``include/eon/ParametersOptions.h:176``; section cpmd
* ``eon:rgpot_options_t.xtb_accuracy`` -- ``double``, default ``1.0``; ``include/eon/ParametersOptions.h:177``; section cpmd
* ``eon:rgpot_options_t.xtb_electronic_temperature`` -- ``double``, default ``300.0``; ``include/eon/ParametersOptions.h:178``; section cpmd
* ``eon:rgpot_options_t.xtb_max_iterations`` -- ``int``, default ``250``; ``include/eon/ParametersOptions.h:179``; section cpmd
* ``eon:rgpot_options_t.xtb_charge`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:180``; section cpmd
* ``eon:rgpot_options_t.xtb_uhf`` -- ``int``, default ``0``; ``include/eon/ParametersOptions.h:181``; section cpmd
* ``eon:rgpot_options_t.task_name`` -- ``std::string``, default ``"omol"``; ``include/eon/ParametersOptions.h:182``; section cpmd
* ``eon:process_search_options_t.minimize_first`` -- ``bool``, default ``true``; ``include/eon/ParametersOptions.h:190``; section Process Search
* ``eon:process_search_options_t.minimization_offset`` -- ``double``, default ``0.2``; ``include/eon/ParametersOptions.h:191``; section Process Search
* ``eon:saddle_search_options_t.max_jump_attempts`` -- ``long``, default ``0``; ``include/eon/ParametersOptions.h:196``; section Saddle Search
* ``eon:saddle_search_options_t.max_iterations`` -- ``long``, default ``1000``; ``include/eon/ParametersOptions.h:197``; section Saddle Search
* ``eon:saddle_search_options_t.method`` -- ``std::string``, default ``"min_mode"``; ``include/eon/ParametersOptions.h:198``; section Saddle Search
* ``eon:saddle_search_options_t.minmode_method`` -- ``std::string``, default ``"dimer"``; ``include/eon/ParametersOptions.h:199``; section Saddle Search
* ``eon:saddle_search_options_t.displace_type`` -- ``std::string``, default ``"load"``; ``include/eon/ParametersOptions.h:200``; section Saddle Search
* ``eon:saddle_search_options_t.displace_atom_list`` -- ``std::vector<long>``, default ``(no source default)``; ``include/eon/ParametersOptions.h:201``; section Saddle Search
* ``eon:saddle_search_options_t.max_energy`` -- ``double``, default ``20.0``; ``include/eon/ParametersOptions.h:202``; section Saddle Search
* ``eon:saddle_search_options_t.displace_magnitude`` -- ``double``, default ``0.1``; ``include/eon/ParametersOptions.h:203``; section Saddle Search
* ``eon:saddle_search_options_t.max_single_displace`` -- ``double``, default ``10.0``; ``include/eon/ParametersOptions.h:204``; section Saddle Search
* ``eon:saddle_search_options_t.displace_radius`` -- ``double``, default ``4.0``; ``include/eon/ParametersOptions.h:205``; section Saddle Search
* ``eon:saddle_search_options_t.converged_force`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:206``; section Saddle Search
* ``eon:saddle_search_options_t.perp_force_ratio`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:207``; section Saddle Search
* ``eon:saddle_search_options_t.nonnegative_displacement_abort`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:208``; section Saddle Search
* ``eon:saddle_search_options_t.nonlocal_count_abort`` -- ``long``, default ``0``; ``include/eon/ParametersOptions.h:209``; section Saddle Search
* ``eon:saddle_search_options_t.nonlocal_distance_abort`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:210``; section Saddle Search
* ``eon:saddle_search_options_t.remove_rotation`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:211``; section Saddle Search
* ``eon:saddle_search_options_t.zero_mode_abort_curvature`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:212``; section Saddle Search
* ``eon:dynamics_t.temperature`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:214``; section Saddle Search
* ``eon:dynamics_t.state_check_interval_input`` -- ``double``, default ``100.0``; ``include/eon/ParametersOptions.h:215``; section Saddle Search
* ``eon:dynamics_t.state_check_interval`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:216``; section Saddle Search
* ``eon:dynamics_t.record_interval_input`` -- ``double``, default ``10.0``; ``include/eon/ParametersOptions.h:217``; section Saddle Search
* ``eon:dynamics_t.record_interval`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:218``; section Saddle Search
* ``eon:dynamics_t.linear_interpolation`` -- ``bool``, default ``true``; ``include/eon/ParametersOptions.h:219``; section Saddle Search
* ``eon:dynamics_t.max_init_curvature`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:220``; section Saddle Search
* ``eon:confine_positive_t.enabled`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:223``; section Saddle Search
* ``eon:confine_positive_t.bowl_breakout`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:224``; section Saddle Search
* ``eon:confine_positive_t.bowl_active`` -- ``long``, default ``20``; ``include/eon/ParametersOptions.h:225``; section Saddle Search
* ``eon:confine_positive_t.min_force`` -- ``double``, default ``0.5``; ``include/eon/ParametersOptions.h:226``; section Saddle Search
* ``eon:confine_positive_t.scale_ratio`` -- ``double``, default ``0.9``; ``include/eon/ParametersOptions.h:227``; section Saddle Search
* ``eon:confine_positive_t.boost`` -- ``double``, default ``10.0``; ``include/eon/ParametersOptions.h:228``; section Saddle Search
* ``eon:confine_positive_t.min_active`` -- ``long``, default ``30``; ``include/eon/ParametersOptions.h:229``; section Saddle Search
* ``eon:optimizer_options_t.method`` -- ``OptType``, default ``OptType::CG``; ``include/eon/ParametersOptions.h:235``; section Optimizer
* ``eon:optimizer_options_t.xtsci_method`` -- ``std::string``, default ``"lbfgs"``; ``include/eon/ParametersOptions.h:236``; section Optimizer
* ``eon:xtsci_t.method`` -- ``std::string``, default ``"lbfgs"``; ``include/eon/ParametersOptions.h:238``; section Optimizer
* ``eon:xtsci_t.qn_step`` -- ``std::string``, default ``"lbfgs"``; ``include/eon/ParametersOptions.h:239``; section Optimizer
* ``eon:xtsci_t.precon`` -- ``std::string``, default ``"none"``; ``include/eon/ParametersOptions.h:240``; section Optimizer
* ``eon:xtsci_t.accept`` -- ``std::string``, default ``"energy"``; ``include/eon/ParametersOptions.h:241``; section Optimizer
* ``eon:xtsci_t.highs`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:242``; section Optimizer
* ``eon:xtsci_t.manifold`` -- ``std::string``, default ``"euclidean"``; ``include/eon/ParametersOptions.h:243``; section Optimizer
* ``eon:optimizer_options_t.convergence_metric`` -- ``std::string``, default ``"norm"``; ``include/eon/ParametersOptions.h:245``; section Optimizer
* ``eon:optimizer_options_t.convergence_metric_label`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:246``; section Optimizer
* ``eon:optimizer_options_t.max_iterations`` -- ``size_t``, default ``1000``; ``include/eon/ParametersOptions.h:247``; section Optimizer
* ``eon:optimizer_options_t.max_move`` -- ``double``, default ``0.2``; ``include/eon/ParametersOptions.h:248``; section Optimizer
* ``eon:optimizer_options_t.converged_force`` -- ``double``, default ``0.01``; ``include/eon/ParametersOptions.h:249``; section Optimizer
* ``eon:optimizer_options_t.time_step_input`` -- ``double``, default ``1.0``; ``include/eon/ParametersOptions.h:250``; section Optimizer
* ``eon:optimizer_options_t.time_step`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:251``; section Optimizer
* ``eon:optimizer_options_t.max_time_step_input`` -- ``double``, default ``2.5``; ``include/eon/ParametersOptions.h:252``; section Optimizer
* ``eon:optimizer_options_t.max_time_step`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:253``; section Optimizer
* ``eon:refine_t.method`` -- ``OptType``, default ``OptType::None``; ``include/eon/ParametersOptions.h:255``; section Optimizer
* ``eon:refine_t.threshold`` -- ``double``, default ``0.5``; ``include/eon/ParametersOptions.h:256``; section Optimizer
* ``eon:lbfgs_t.memory`` -- ``long``, default ``20``; ``include/eon/ParametersOptions.h:259``; section Optimizer
* ``eon:lbfgs_t.inverse_curvature`` -- ``double``, default ``0.01``; ``include/eon/ParametersOptions.h:260``; section Optimizer
* ``eon:lbfgs_t.max_inverse_curvature`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:261``; section Optimizer
* ``eon:lbfgs_t.auto_scale`` -- ``bool``, default ``true``; ``include/eon/ParametersOptions.h:262``; section Optimizer
* ``eon:lbfgs_t.angle_reset`` -- ``bool``, default ``true``; ``include/eon/ParametersOptions.h:263``; section Optimizer
* ``eon:lbfgs_t.distance_reset`` -- ``bool``, default ``true``; ``include/eon/ParametersOptions.h:264``; section Optimizer
* ``eon:lbfgs_t.curvature`` -- ``std::string``, default ``"reset"``; ``include/eon/ParametersOptions.h:267``; section Optimizer
* ``eon:lbfgs_t.project_rigid`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:270``; section Optimizer
* ``eon:lbfgs_t.secant`` -- ``std::string``, default ``"standard"``; ``include/eon/ParametersOptions.h:271``; section Optimizer
* ``eon:lbfgs_t.precon`` -- ``std::string``, default ``"none"``; ``include/eon/ParametersOptions.h:272``; section Optimizer
* ``eon:lbfgs_t.step`` -- ``std::string``, default ``"lbfgs"``; ``include/eon/ParametersOptions.h:273``; section Optimizer
* ``eon:lbfgs_t.h0`` -- ``std::string``, default ``"sy_yy"``; ``include/eon/ParametersOptions.h:274``; section Optimizer
* ``eon:lbfgs_t.accept`` -- ``std::string``, default ``"energy"``; ``include/eon/ParametersOptions.h:275``; section Optimizer
* ``eon:lbfgs_t.extra_updates`` -- ``long``, default ``0``; ``include/eon/ParametersOptions.h:276``; section Optimizer
* ``eon:lbfgs_t.cautious_eps`` -- ``double``, default ``1.0e-6``; ``include/eon/ParametersOptions.h:277``; section Optimizer
* ``eon:lbfgs_t.cautious_alpha`` -- ``double``, default ``0.01``; ``include/eon/ParametersOptions.h:278``; section Optimizer
* ``eon:lbfgs_t.precon_A`` -- ``double``, default ``3.0``; ``include/eon/ParametersOptions.h:279``; section Optimizer
* ``eon:lbfgs_t.precon_mu`` -- ``double``, default ``1.0``; ``include/eon/ParametersOptions.h:280``; section Optimizer
* ``eon:lbfgs_t.precon_rcut`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:281``; section Optimizer
* ``eon:cg_t.no_overshooting`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:284``; section Optimizer
* ``eon:cg_t.knock_out_max_move`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:285``; section Optimizer
* ``eon:cg_t.line_search`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:286``; section Optimizer
* ``eon:cg_t.line_converged`` -- ``double``, default ``0.1``; ``include/eon/ParametersOptions.h:287``; section Optimizer
* ``eon:cg_t.line_search_max_iter`` -- ``long``, default ``10``; ``include/eon/ParametersOptions.h:288``; section Optimizer
* ``eon:cg_t.max_iter_before_reset`` -- ``long``, default ``0``; ``include/eon/ParametersOptions.h:289``; section Optimizer
* ``eon:quickmin_t.steepest_descent`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:292``; section Optimizer
* ``eon:sd_t.alpha`` -- ``double``, default ``0.1``; ``include/eon/ParametersOptions.h:295``; section Optimizer
* ``eon:sd_t.two_point`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:296``; section Optimizer
* ``eon:dimer_options_t.rotation_angle`` -- ``double``, default ``0.005``; ``include/eon/ParametersOptions.h:302``; section Dimer
* ``eon:dimer_options_t.improved`` -- ``bool``, default ``true``; ``include/eon/ParametersOptions.h:303``; section Dimer
* ``eon:dimer_options_t.converged_angle`` -- ``double``, default ``5.0``; ``include/eon/ParametersOptions.h:304``; section Dimer
* ``eon:dimer_options_t.max_iterations`` -- ``long``, default ``1000``; ``include/eon/ParametersOptions.h:305``; section Dimer
* ``eon:dimer_options_t.opt_method`` -- ``OptType``, default ``OptType::CG``; ``include/eon/ParametersOptions.h:306``; section Dimer
* ``eon:dimer_options_t.rotations_max`` -- ``long``, default ``10``; ``include/eon/ParametersOptions.h:307``; section Dimer
* ``eon:dimer_options_t.rotations_min`` -- ``long``, default ``1``; ``include/eon/ParametersOptions.h:308``; section Dimer
* ``eon:dimer_options_t.torque_max`` -- ``double``, default ``1.0``; ``include/eon/ParametersOptions.h:309``; section Dimer
* ``eon:dimer_options_t.torque_min`` -- ``double``, default ``0.1``; ``include/eon/ParametersOptions.h:310``; section Dimer
* ``eon:dimer_options_t.remove_rotation`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:311``; section Dimer
* ``eon:dimer_options_t.rotation_backend`` -- ``DimerRotationBackend``, default ``DimerRotationBackend::Classical``; ``include/eon/ParametersOptions.h:314``; section Dimer
* ``eon:dimer_options_t.lor_residual_tol`` -- ``double``, default ``0.1``; ``include/eon/ParametersOptions.h:317``; section Dimer
* ``eon:gpr_dimer_options_t.rotation_angle`` -- ``double``, default ``0.005``; ``include/eon/ParametersOptions.h:322``; section GPR Dimer
* ``eon:gpr_dimer_options_t.converged_angle`` -- ``double``, default ``0.08``; ``include/eon/ParametersOptions.h:323``; section GPR Dimer
* ``eon:gpr_dimer_options_t.relax_conv_angle`` -- ``double``, default ``0.001``; ``include/eon/ParametersOptions.h:324``; section GPR Dimer
* ``eon:gpr_dimer_options_t.init_rotations_max`` -- ``long``, default ``6``; ``include/eon/ParametersOptions.h:325``; section GPR Dimer
* ``eon:gpr_dimer_options_t.relax_rotations_max`` -- ``long``, default ``10``; ``include/eon/ParametersOptions.h:326``; section GPR Dimer
* ``eon:gpr_dimer_options_t.divisor_t_dimer_gp`` -- ``long``, default ``10``; ``include/eon/ParametersOptions.h:327``; section GPR Dimer
* ``eon:gpr_dimer_options_t.max_outer_iterations`` -- ``long``, default ``300``; ``include/eon/ParametersOptions.h:328``; section GPR Dimer
* ``eon:gpr_dimer_options_t.max_inner_iterations`` -- ``long``, default ``1000``; ``include/eon/ParametersOptions.h:329``; section GPR Dimer
* ``eon:gpr_dimer_options_t.midpoint_max_disp`` -- ``double``, default ``0.5``; ``include/eon/ParametersOptions.h:330``; section GPR Dimer
* ``eon:gpr_dimer_options_t.rot_opt_method`` -- ``std::string``, default ``"lbfgs"``; ``include/eon/ParametersOptions.h:331``; section GPR Dimer
* ``eon:gpr_dimer_options_t.trans_opt_method`` -- ``std::string``, default ``"lbfgs"``; ``include/eon/ParametersOptions.h:332``; section GPR Dimer
* ``eon:gpr_dimer_options_t.active_radius`` -- ``double``, default ``5.0``; ``include/eon/ParametersOptions.h:333``; section GPR Dimer
* ``eon:gpr_dimer_options_t.dimer_sep`` -- ``double``, default ``0.01``; ``include/eon/ParametersOptions.h:334``; section GPR Dimer
* ``eon:gpr_dimer_options_t.conv_step`` -- ``double``, default ``0.1``; ``include/eon/ParametersOptions.h:335``; section GPR Dimer
* ``eon:gpr_dimer_options_t.max_step`` -- ``double``, default ``0.1``; ``include/eon/ParametersOptions.h:336``; section GPR Dimer
* ``eon:gpr_dimer_options_t.ratio_at_limit`` -- ``double``, default ``0.66667``; ``include/eon/ParametersOptions.h:337``; section GPR Dimer
* ``eon:gpr_dimer_options_t.init_rot_gp`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:338``; section GPR Dimer
* ``eon:gpr_dimer_options_t.init_trans_gp`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:339``; section GPR Dimer
* ``eon:gpr_dimer_options_t.many_iterations`` -- ``bool``, default ``true``; ``include/eon/ParametersOptions.h:340``; section GPR Dimer
* ``eon:gpr_params_t.hyper_opt_method`` -- ``std::string``, default ``"scg"``; ``include/eon/ParametersOptions.h:342``; section GPR Dimer
* ``eon:gpr_params_t.sigma2`` -- ``double``, default ``1e-8``; ``include/eon/ParametersOptions.h:343``; section GPR Dimer
* ``eon:gpr_params_t.jitter_sigma2`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:344``; section GPR Dimer
* ``eon:gpr_params_t.noise_sigma2`` -- ``double``, default ``1e-8``; ``include/eon/ParametersOptions.h:345``; section GPR Dimer
* ``eon:gpr_params_t.prior_mu`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:346``; section GPR Dimer
* ``eon:gpr_params_t.prior_sigma2`` -- ``double``, default ``1.0``; ``include/eon/ParametersOptions.h:347``; section GPR Dimer
* ``eon:gpr_params_t.prior_nu`` -- ``long``, default ``20``; ``include/eon/ParametersOptions.h:348``; section GPR Dimer
* ``eon:opt_params_t.check_derivatives`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:351``; section GPR Dimer
* ``eon:opt_params_t.max_iterations`` -- ``int``, default ``400``; ``include/eon/ParametersOptions.h:352``; section GPR Dimer
* ``eon:opt_params_t.tol_func`` -- ``double``, default ``1e-4``; ``include/eon/ParametersOptions.h:353``; section GPR Dimer
* ``eon:opt_params_t.tol_sol`` -- ``double``, default ``1e-4``; ``include/eon/ParametersOptions.h:354``; section GPR Dimer
* ``eon:opt_params_t.lambda_limit`` -- ``long``, default ``static_cast<long>(1e17)``; ``include/eon/ParametersOptions.h:355``; section GPR Dimer
* ``eon:opt_params_t.lambda_init`` -- ``long``, default ``10``; ``include/eon/ParametersOptions.h:356``; section GPR Dimer
* ``eon:prune_params_t.use_prune`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:359``; section GPR Dimer
* ``eon:prune_params_t.begin`` -- ``int``, default ``8``; ``include/eon/ParametersOptions.h:360``; section GPR Dimer
* ``eon:prune_params_t.n_vals`` -- ``int``, default ``3``; ``include/eon/ParametersOptions.h:361``; section GPR Dimer
* ``eon:prune_params_t.threshold`` -- ``double``, default ``0.5``; ``include/eon/ParametersOptions.h:362``; section GPR Dimer
* ``eon:debug_params_t.report_level`` -- ``int``, default ``1``; ``include/eon/ParametersOptions.h:365``; section GPR Dimer
* ``eon:debug_params_t.debug_level`` -- ``int``, default ``2``; ``include/eon/ParametersOptions.h:366``; section GPR Dimer
* ``eon:debug_params_t.out_dir`` -- ``std::string``, default ``"output"``; ``include/eon/ParametersOptions.h:367``; section GPR Dimer
* ``eon:debug_params_t.pos_file`` -- ``std::string``, default ``"position"``; ``include/eon/ParametersOptions.h:368``; section GPR Dimer
* ``eon:debug_params_t.energy_file`` -- ``std::string``, default ``"energy"``; ``include/eon/ParametersOptions.h:369``; section GPR Dimer
* ``eon:debug_params_t.grad_file`` -- ``std::string``, default ``"gradient"``; ``include/eon/ParametersOptions.h:370``; section GPR Dimer
* ``eon:debug_params_t.out_ext`` -- ``std::string``, default ``"dat"``; ``include/eon/ParametersOptions.h:371``; section GPR Dimer
* ``eon:debug_params_t.offset_mid_point`` -- ``double``, default ``3.0``; ``include/eon/ParametersOptions.h:372``; section GPR Dimer
* ``eon:debug_params_t.dy`` -- ``double``, default ``0.1``; ``include/eon/ParametersOptions.h:373``; section GPR Dimer
* ``eon:debug_params_t.dz`` -- ``double``, default ``0.1``; ``include/eon/ParametersOptions.h:374``; section GPR Dimer
* ``eon:gp_surrogate_options_t.enabled`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:380``; section GP Surrogate
* ``eon:gp_surrogate_options_t.sub_job`` -- ``JobType``, default ``JobType::Unknown``; ``include/eon/ParametersOptions.h:381``; section GP Surrogate
* ``eon:gp_surrogate_options_t.uncertainty`` -- ``double``, default ``0.05``; ``include/eon/ParametersOptions.h:382``; section GP Surrogate
* ``eon:gp_surrogate_options_t.linear_path_always`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:383``; section GP Surrogate
* ``eon:gp_surrogate_options_t.potential`` -- ``PotType``, default ``PotType::CatLearn``; ``include/eon/ParametersOptions.h:384``; section GP Surrogate
* ``eon:catlearn_options_t.path`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:389``; section CatLearn
* ``eon:catlearn_options_t.model`` -- ``std::string``, default ``"gp"``; ``include/eon/ParametersOptions.h:390``; section CatLearn
* ``eon:catlearn_options_t.prior`` -- ``std::string``, default ``"median"``; ``include/eon/ParametersOptions.h:391``; section CatLearn
* ``eon:catlearn_options_t.use_deriv`` -- ``bool``, default ``true``; ``include/eon/ParametersOptions.h:392``; section CatLearn
* ``eon:catlearn_options_t.use_fingerprint`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:393``; section CatLearn
* ``eon:catlearn_options_t.parallel`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:394``; section CatLearn
* ``eon:ase_orca_options_t.path`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:399``; section ASE_ORCA
* ``eon:ase_orca_options_t.nproc`` -- ``std::string``, default ``"1"``; ``include/eon/ParametersOptions.h:400``; section ASE_ORCA
* ``eon:ase_orca_options_t.simpleinput`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:401``; section ASE_ORCA
* ``eon:ase_orca_options_t.charge`` -- ``int``, default ``0``; ``include/eon/ParametersOptions.h:402``; section ASE_ORCA
* ``eon:ase_orca_options_t.multiplicity`` -- ``int``, default ``1``; ``include/eon/ParametersOptions.h:403``; section ASE_ORCA
* ``eon:ase_nwchem_options_t.path`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:408``; section ASE_NWCHEM
* ``eon:ase_nwchem_options_t.nproc`` -- ``std::string``, default ``"1"``; ``include/eon/ParametersOptions.h:409``; section ASE_NWCHEM
* ``eon:ase_nwchem_options_t.mpi_launcher`` -- ``std::string``, default ``"mpirun"``; ``include/eon/ParametersOptions.h:411``; section ASE_NWCHEM
* ``eon:ase_nwchem_options_t.multiplicity`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:412``; section ASE_NWCHEM
* ``eon:ase_nwchem_options_t.scf_thresh`` -- ``double``, default ``1e-5``; ``include/eon/ParametersOptions.h:413``; section ASE_NWCHEM
* ``eon:ase_nwchem_options_t.scf_maxiter`` -- ``long``, default ``200``; ``include/eon/ParametersOptions.h:414``; section ASE_NWCHEM
* ``eon:ase_nwchem_options_t.basis`` -- ``std::string``, default ``"3-21G"``; ``include/eon/ParametersOptions.h:415``; section ASE_NWCHEM
* ``eon:ase_nwchem_options_t.memory`` -- ``std::string``, default ``"2 gb"``; ``include/eon/ParametersOptions.h:416``; section ASE_NWCHEM
* ``eon:metatomic_options_t.model_path`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:421``; section Metatomic
* ``eon:metatomic_options_t.device`` -- ``std::string``, default ``"cpu"``; ``include/eon/ParametersOptions.h:422``; section Metatomic
* ``eon:metatomic_options_t.length_unit`` -- ``std::string``, default ``"angstrom"``; ``include/eon/ParametersOptions.h:423``; section Metatomic
* ``eon:metatomic_options_t.extensions_directory`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:424``; section Metatomic
* ``eon:metatomic_options_t.check_consistency`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:425``; section Metatomic
* ``eon:metatomic_options_t.uncertainty_threshold`` -- ``double``, default ``-1.0``; ``include/eon/ParametersOptions.h:426``; section Metatomic
* ``eon:metatomic_options_t.energy_output`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:429``; section Metatomic
* ``eon:metatomic_options_t.energy_uncertainty_output`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:430``; section Metatomic
* ``eon:metatomic_options_t.force_output`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:433``; section Metatomic
* ``eon:metatomic_options_t.non_conservative`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:436``; section Metatomic
* ``eon:metatomic_options_t.random_rotation`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:439``; section Metatomic
* ``eon:metatomic_options_t.n_symmetry_rotations`` -- ``long``, default ``0``; ``include/eon/ParametersOptions.h:443``; section Metatomic
* ``eon:metatomic_options_t.deterministic`` -- ``bool``, default ``true``; ``include/eon/ParametersOptions.h:447``; section Metatomic
* ``eon:metatomic_options_t.deterministic_strict`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:450``; section Metatomic
* ``eon:variants_t.base`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:452``; section Metatomic
* ``eon:variants_t.energy`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:453``; section Metatomic
* ``eon:variants_t.energy_uncertainty`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:454``; section Metatomic
* ``eon:variants_t.force`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:455``; section Metatomic
* ``eon:lanczos_options_t.tolerance`` -- ``double``, default ``0.01``; ``include/eon/ParametersOptions.h:464``; section Lanczos
* ``eon:lanczos_options_t.max_iterations`` -- ``long``, default ``20``; ``include/eon/ParametersOptions.h:465``; section Lanczos
* ``eon:lanczos_options_t.quit_early`` -- ``bool``, default ``true``; ``include/eon/ParametersOptions.h:466``; section Lanczos
* ``eon:lanczos_options_t.phva_atoms`` -- ``std::string``, default ``"All"``; ``include/eon/ParametersOptions.h:467``; section Lanczos
* ``eon:davidson_options_t.tolerance`` -- ``double``, default ``0.01``; ``include/eon/ParametersOptions.h:472``; section Davidson
* ``eon:davidson_options_t.max_iterations`` -- ``long``, default ``20``; ``include/eon/ParametersOptions.h:473``; section Davidson
* ``eon:davidson_options_t.diagonal_preconditioner`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:476``; section Davidson
* ``eon:davidson_options_t.phva_atoms`` -- ``std::string``, default ``"All"``; ``include/eon/ParametersOptions.h:478``; section Davidson
* ``eon:prefactor_options_t.default_value`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:483``; section Prefactor
* ``eon:prefactor_options_t.max_value`` -- ``double``, default ``1e+21``; ``include/eon/ParametersOptions.h:484``; section Prefactor
* ``eon:prefactor_options_t.min_value`` -- ``double``, default ``1e+9``; ``include/eon/ParametersOptions.h:485``; section Prefactor
* ``eon:prefactor_options_t.within_radius`` -- ``double``, default ``3.3``; ``include/eon/ParametersOptions.h:486``; section Prefactor
* ``eon:prefactor_options_t.min_displacement`` -- ``double``, default ``0.25``; ``include/eon/ParametersOptions.h:487``; section Prefactor
* ``eon:prefactor_options_t.rate`` -- ``std::string``, default ``"htst"``; ``include/eon/ParametersOptions.h:488``; section Prefactor
* ``eon:prefactor_options_t.configuration`` -- ``std::string``, default ``"reactant"``; ``include/eon/ParametersOptions.h:489``; section Prefactor
* ``eon:prefactor_options_t.all_free_atoms`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:490``; section Prefactor
* ``eon:prefactor_options_t.filter_scheme`` -- ``std::string``, default ``"fraction"``; ``include/eon/ParametersOptions.h:491``; section Prefactor
* ``eon:prefactor_options_t.filter_fraction`` -- ``double``, default ``0.90``; ``include/eon/ParametersOptions.h:492``; section Prefactor
* ``eon:hessian_options_t.phva_atoms`` -- ``std::string``, default ``"All"``; ``include/eon/ParametersOptions.h:500``; section Hessian
* ``eon:hessian_options_t.zero_freq_value`` -- ``double``, default ``1e-6``; ``include/eon/ParametersOptions.h:501``; section Hessian
* ``eon:hessian_options_t.fd_scheme`` -- ``std::string``, default ``"one_sided"``; ``include/eon/ParametersOptions.h:506``; section Hessian
* ``eon:hessian_options_t.resume`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:508``; section Hessian
* ``eon:hessian_options_t.checkpoint_path`` -- ``std::string``, default ``""``; ``include/eon/ParametersOptions.h:510``; section Hessian
* ``eon:hessian_options_t.write_modes`` -- ``bool``, default ``true``; ``include/eon/ParametersOptions.h:514``; section Hessian
* ``eon:neb_options_t.image_count`` -- ``long``, default ``5``; ``include/eon/ParametersOptions.h:519``; section Nudged Elastic Band
* ``eon:neb_options_t.max_iterations`` -- ``long``, default ``1000``; ``include/eon/ParametersOptions.h:520``; section Nudged Elastic Band
* ``eon:neb_options_t.opt_method`` -- ``OptType``, default ``OptType::LBFGS``; ``include/eon/ParametersOptions.h:521``; section Nudged Elastic Band
* ``eon:neb_options_t.force_tolerance`` -- ``double``, default ``0.01``; ``include/eon/ParametersOptions.h:522``; section Nudged Elastic Band
* ``eon:mmf_peak_options_t.enabled`` -- ``bool``, default ``true``; ``include/eon/ParametersOptions.h:524``; section Nudged Elastic Band
* ``eon:mmf_peak_options_t.tolerance`` -- ``double``, default ``0.05``; ``include/eon/ParametersOptions.h:525``; section Nudged Elastic Band
* ``eon:neb_options_t.match_endpoints`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:528``; section Nudged Elastic Band
* ``eon:neb_options_t.match_method`` -- ``std::string``, default ``"ira"``; ``include/eon/ParametersOptions.h:530``; section Nudged Elastic Band
* ``eon:spring_options_t.constant`` -- ``double``, default ``5.0``; ``include/eon/ParametersOptions.h:533``; section Nudged Elastic Band
* ``eon:spring_options_t.use_elastic_band`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:534``; section Nudged Elastic Band
* ``eon:spring_options_t.doubly_nudged`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:535``; section Nudged Elastic Band
* ``eon:spring_options_t.use_switching`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:536``; section Nudged Elastic Band
* ``eon:energy_weighting_t.enabled`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:539``; section Nudged Elastic Band
* ``eon:energy_weighting_t.trigger`` -- ``double``, default ``10.0``; ``include/eon/ParametersOptions.h:540``; section Nudged Elastic Band
* ``eon:energy_weighting_t.k_min`` -- ``double``, default ``0.97``; ``include/eon/ParametersOptions.h:541``; section Nudged Elastic Band
* ``eon:energy_weighting_t.k_max`` -- ``double``, default ``9.7``; ``include/eon/ParametersOptions.h:542``; section Nudged Elastic Band
* ``eon:onsager_machlup_t.enabled`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:545``; section Nudged Elastic Band
* ``eon:onsager_machlup_t.optimize_k`` -- ``bool``, default ``true``; ``include/eon/ParametersOptions.h:546``; section Nudged Elastic Band
* ``eon:onsager_machlup_t.k_scale`` -- ``double``, default ``1.0``; ``include/eon/ParametersOptions.h:547``; section Nudged Elastic Band
* ``eon:onsager_machlup_t.k_min`` -- ``double``, default ``0.1``; ``include/eon/ParametersOptions.h:548``; section Nudged Elastic Band
* ``eon:onsager_machlup_t.k_max`` -- ``double``, default ``100.0``; ``include/eon/ParametersOptions.h:549``; section Nudged Elastic Band
* ``eon:climbing_image_options_t.enabled`` -- ``bool``, default ``true``; ``include/eon/ParametersOptions.h:554``; section Nudged Elastic Band
* ``eon:climbing_image_options_t.converged_only`` -- ``bool``, default ``true``; ``include/eon/ParametersOptions.h:555``; section Nudged Elastic Band
* ``eon:climbing_image_options_t.band_slack`` -- ``double``, default ``10.0``; ``include/eon/ParametersOptions.h:559``; section Nudged Elastic Band
* ``eon:climbing_image_options_t.use_old_tangent`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:560``; section Nudged Elastic Band
* ``eon:climbing_image_options_t.trigger_force`` -- ``double``, default ``std::numeric_limits<double>::infinity()``; ``include/eon/ParametersOptions.h:561``; section Nudged Elastic Band
* ``eon:climbing_image_options_t.trigger_factor`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:562``; section Nudged Elastic Band
* ``eon:hybrid_dimer_t.use_mmf`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:565``; section Nudged Elastic Band
* ``eon:hybrid_dimer_t.trigger_force`` -- ``double``, default ``0.1``; ``include/eon/ParametersOptions.h:566``; section Nudged Elastic Band
* ``eon:hybrid_dimer_t.max_steps`` -- ``long``, default ``1000``; ``include/eon/ParametersOptions.h:567``; section Nudged Elastic Band
* ``eon:hybrid_dimer_t.ci_stability_count`` -- ``long``, default ``5``; ``include/eon/ParametersOptions.h:568``; section Nudged Elastic Band
* ``eon:hybrid_dimer_t.angle_tol`` -- ``double``, default ``0.7071``; ``include/eon/ParametersOptions.h:569``; section Nudged Elastic Band
* ``eon:hybrid_dimer_t.trigger_factor`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:570``; section Nudged Elastic Band
* ``eon:hybrid_dimer_t.restore_unhelpful`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:573``; section Nudged Elastic Band
* ``eon:zoom_options_t.enabled`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:582``; section Nudged Elastic Band
* ``eon:zoom_options_t.alpha`` -- ``double``, default ``0.5``; ``include/eon/ParametersOptions.h:583``; section Nudged Elastic Band
* ``eon:zoom_options_t.offset`` -- ``int``, default ``1``; ``include/eon/ParametersOptions.h:584``; section Nudged Elastic Band
* ``eon:zoom_options_t.Mode`` -- ``enum class``, default ``Auto, Manual``; ``include/eon/ParametersOptions.h:585``; section Nudged Elastic Band
* ``eon:zoom_options_t.mode`` -- ``Mode``, default ``Mode::Auto``; ``include/eon/ParametersOptions.h:586``; section Nudged Elastic Band
* ``eon:zoom_options_t.activation_threshold`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:587``; section Nudged Elastic Band
* ``eon:zoom_options_t.Interpolation`` -- ``enum class``, default ``Cubic, Linear``; ``include/eon/ParametersOptions.h:588``; section Nudged Elastic Band
* ``eon:zoom_options_t.interpolation`` -- ``Interpolation``, default ``Interpolation::Cubic``; ``include/eon/ParametersOptions.h:589``; section Nudged Elastic Band
* ``eon:zoom_options_t.stability_count`` -- ``int``, default ``5``; ``include/eon/ParametersOptions.h:590``; section Nudged Elastic Band
* ``eon:zoom_options_t.max_iterations`` -- ``int``, default ``0``; ``include/eon/ParametersOptions.h:591``; section Nudged Elastic Band
* ``eon:path_initialization_t.method`` -- ``NEBInit``, default ``NEBInit::LINEAR``; ``include/eon/ParametersOptions.h:595``; section Nudged Elastic Band
* ``eon:path_initialization_t.input_path`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:596``; section Nudged Elastic Band
* ``eon:path_initialization_t.max_iterations`` -- ``int``, default ``5000``; ``include/eon/ParametersOptions.h:597``; section Nudged Elastic Band
* ``eon:path_initialization_t.nsteps`` -- ``int``, default ``250``; ``include/eon/ParametersOptions.h:598``; section Nudged Elastic Band
* ``eon:path_initialization_t.max_move`` -- ``double``, default ``0.1``; ``include/eon/ParametersOptions.h:599``; section Nudged Elastic Band
* ``eon:path_initialization_t.force_tolerance`` -- ``double``, default ``0.001``; ``include/eon/ParametersOptions.h:600``; section Nudged Elastic Band
* ``eon:path_initialization_t.sidpp_alpha`` -- ``double``, default ``0.33``; ``include/eon/ParametersOptions.h:601``; section Nudged Elastic Band; rgconf ``band.PathInitConfig.sidppAlphaGrow``; eOn ``path_initialization_t.sidpp_alpha``. Fraction of the open gap at which the alternating growth places a new image. eOn defaults to 0.33 and the schema to 0.5.
* ``eon:path_initialization_t.sidpp_frontier_tol`` -- ``double``, default ``0.01``; ``include/eon/ParametersOptions.h:602``; section Nudged Elastic Band; rgconf ``band.PathInitConfig.sidppFrontierTolerance``; eOn ``path_initialization_t.sidpp_frontier_tol``. Residual above which a growth stage relaxes again before the next image is added.
* ``eon:path_initialization_t.sidpp_reparam`` -- ``bool``, default ``true``; ``include/eon/ParametersOptions.h:603``; section Nudged Elastic Band; rgconf ``band.PathInitConfig.sidppReparameterize``; eOn ``path_initialization_t.sidpp_reparam``. Places the grown path at equal arc length before the last relaxation.
* ``eon:path_initialization_t.sidpp_ideal_ksp`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:604``; section Nudged Elastic Band
* ``eon:path_initialization_t.opt_method`` -- ``OptType``, default ``OptType::LBFGS``; ``include/eon/ParametersOptions.h:605``; section Nudged Elastic Band
* ``eon:path_initialization_t.oversampling`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:606``; section Nudged Elastic Band
* ``eon:path_initialization_t.oversampling_factor`` -- ``int``, default ``3``; ``include/eon/ParametersOptions.h:607``; section Nudged Elastic Band
* ``eon:endpoint_options_t.minimize`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:611``; section Nudged Elastic Band
* ``eon:endpoint_options_t.use_path_file`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:612``; section Nudged Elastic Band
* ``eon:solid_state_options_t.enabled`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:618``; section Nudged Elastic Band
* ``eon:solid_state_options_t.weight`` -- ``double``, default ``1.0``; ``include/eon/ParametersOptions.h:619``; section Nudged Elastic Band
* ``eon:solid_state_options_t.pressure`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:622``; section Nudged Elastic Band
* ``eon:dynamics_options_t.time_step_input`` -- ``double``, default ``1.0``; ``include/eon/ParametersOptions.h:628``; section Molecular Dynamics
* ``eon:dynamics_options_t.time_step`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:629``; section Molecular Dynamics
* ``eon:dynamics_options_t.time_input`` -- ``double``, default ``1000.0``; ``include/eon/ParametersOptions.h:630``; section Molecular Dynamics
* ``eon:dynamics_options_t.time`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:631``; section Molecular Dynamics
* ``eon:dynamics_options_t.steps`` -- ``long``, default ``0``; ``include/eon/ParametersOptions.h:632``; section Molecular Dynamics
* ``eon:parallel_replica_options_t.refine_transition`` -- ``bool``, default ``true``; ``include/eon/ParametersOptions.h:637``; section Parallel Replica
* ``eon:parallel_replica_options_t.auto_stop`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:638``; section Parallel Replica
* ``eon:parallel_replica_options_t.dephase_loop_stop`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:639``; section Parallel Replica
* ``eon:parallel_replica_options_t.dephase_time_input`` -- ``double``, default ``1000.0``; ``include/eon/ParametersOptions.h:640``; section Parallel Replica
* ``eon:parallel_replica_options_t.dephase_time`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:641``; section Parallel Replica
* ``eon:parallel_replica_options_t.dephase_loop_max`` -- ``long``, default ``5``; ``include/eon/ParametersOptions.h:642``; section Parallel Replica
* ``eon:parallel_replica_options_t.state_check_interval_input`` -- ``double``, default ``1000.0``; ``include/eon/ParametersOptions.h:643``; section Parallel Replica
* ``eon:parallel_replica_options_t.state_check_interval`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:644``; section Parallel Replica
* ``eon:parallel_replica_options_t.record_interval_input`` -- ``double``, default ``50.0``; ``include/eon/ParametersOptions.h:645``; section Parallel Replica
* ``eon:parallel_replica_options_t.record_interval`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:646``; section Parallel Replica
* ``eon:parallel_replica_options_t.corr_time_input`` -- ``double``, default ``1000.0``; ``include/eon/ParametersOptions.h:647``; section Parallel Replica
* ``eon:parallel_replica_options_t.corr_time`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:648``; section Parallel Replica
* ``eon:tad_options_t.low_temperature`` -- ``double``, default ``300.0``; ``include/eon/ParametersOptions.h:653``; section Temperature Accelerated Dynamics
* ``eon:tad_options_t.min_prefactor`` -- ``double``, default ``0.001``; ``include/eon/ParametersOptions.h:654``; section Temperature Accelerated Dynamics
* ``eon:tad_options_t.confidence`` -- ``double``, default ``0.001``; ``include/eon/ParametersOptions.h:655``; section Temperature Accelerated Dynamics
* ``eon:thermostat_options_t.kind`` -- ``std::string``, default ``"none"``; ``include/eon/ParametersOptions.h:660``; section Thermostat
* ``eon:thermostat_options_t.andersen_alpha`` -- ``double``, default ``1.0``; ``include/eon/ParametersOptions.h:661``; section Thermostat
* ``eon:thermostat_options_t.andersen_tcol_input`` -- ``double``, default ``100.0``; ``include/eon/ParametersOptions.h:662``; section Thermostat
* ``eon:thermostat_options_t.andersen_tcol`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:663``; section Thermostat
* ``eon:thermostat_options_t.nose_mass`` -- ``double``, default ``1.0``; ``include/eon/ParametersOptions.h:664``; section Thermostat
* ``eon:thermostat_options_t.langevin_friction_input`` -- ``double``, default ``0.01``; ``include/eon/ParametersOptions.h:665``; section Thermostat
* ``eon:thermostat_options_t.langevin_friction`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:666``; section Thermostat
* ``eon:thermostat_options_t.path_beads`` -- ``long``, default ``8``; ``include/eon/ParametersOptions.h:667``; section Thermostat
* ``eon:thermostat_options_t.path_springs`` -- ``std::string``, default ``"trotter"``; ``include/eon/ParametersOptions.h:668``; section Thermostat
* ``eon:thermostat_options_t.path_eco_omega_max`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:669``; section Thermostat
* ``eon:thermostat_options_t.path_gle_file`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:670``; section Thermostat
* ``eon:thermostat_options_t.path_pile_tau_input`` -- ``double``, default ``100.0``; ``include/eon/ParametersOptions.h:671``; section Thermostat
* ``eon:thermostat_options_t.path_pile_tau`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:672``; section Thermostat
* ``eon:thermostat_options_t.path_pile_scale`` -- ``double``, default ``1.0``; ``include/eon/ParametersOptions.h:673``; section Thermostat
* ``eon:thermostat_options_t.path_seed`` -- ``std::uint64_t``, default ``1``; ``include/eon/ParametersOptions.h:674``; section Thermostat
* ``eon:replica_exchange_options_t.temperature_distribution`` -- ``std::string``, default ``"exponential"``; ``include/eon/ParametersOptions.h:679``; section Replica Exchange
* ``eon:replica_exchange_options_t.replicas`` -- ``long``, default ``10``; ``include/eon/ParametersOptions.h:680``; section Replica Exchange
* ``eon:replica_exchange_options_t.exchange_trials`` -- ``long``, default ``10``; ``include/eon/ParametersOptions.h:681``; section Replica Exchange
* ``eon:replica_exchange_options_t.sampling_time_input`` -- ``double``, default ``1000.0``; ``include/eon/ParametersOptions.h:682``; section Replica Exchange
* ``eon:replica_exchange_options_t.sampling_time`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:683``; section Replica Exchange
* ``eon:replica_exchange_options_t.temperature_high`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:684``; section Replica Exchange
* ``eon:replica_exchange_options_t.temperature_low`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:685``; section Replica Exchange
* ``eon:replica_exchange_options_t.exchange_period_input`` -- ``double``, default ``100.0``; ``include/eon/ParametersOptions.h:686``; section Replica Exchange
* ``eon:replica_exchange_options_t.exchange_period`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:687``; section Replica Exchange
* ``eon:hyperdynamics_options_t.bias_potential`` -- ``std::string``, default ``"none"``; ``include/eon/ParametersOptions.h:692``; section Bond Boost / Hyperdynamics
* ``eon:hyperdynamics_options_t.boost_atom_list`` -- ``std::string``, default ``"All"``; ``include/eon/ParametersOptions.h:693``; section Bond Boost / Hyperdynamics
* ``eon:hyperdynamics_options_t.rmd_time_input`` -- ``double``, default ``100.0``; ``include/eon/ParametersOptions.h:694``; section Bond Boost / Hyperdynamics
* ``eon:hyperdynamics_options_t.rmd_time`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:695``; section Bond Boost / Hyperdynamics
* ``eon:hyperdynamics_options_t.dvmax`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:696``; section Bond Boost / Hyperdynamics
* ``eon:hyperdynamics_options_t.qrr`` -- ``double``, default ``0.2``; ``include/eon/ParametersOptions.h:697``; section Bond Boost / Hyperdynamics
* ``eon:hyperdynamics_options_t.prr`` -- ``double``, default ``0.95``; ``include/eon/ParametersOptions.h:698``; section Bond Boost / Hyperdynamics
* ``eon:hyperdynamics_options_t.qcut`` -- ``double``, default ``3.0``; ``include/eon/ParametersOptions.h:699``; section Bond Boost / Hyperdynamics
* ``eon:basin_hopping_options_t.displacement`` -- ``double``, default ``0.5``; ``include/eon/ParametersOptions.h:704``; section Basin Hopping
* ``eon:basin_hopping_options_t.initial_random_structure_probability`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:705``; section Basin Hopping
* ``eon:basin_hopping_options_t.push_apart_distance`` -- ``double``, default ``0.4``; ``include/eon/ParametersOptions.h:706``; section Basin Hopping
* ``eon:basin_hopping_options_t.steps`` -- ``long``, default ``10000``; ``include/eon/ParametersOptions.h:707``; section Basin Hopping
* ``eon:basin_hopping_options_t.quenching_steps`` -- ``long``, default ``0``; ``include/eon/ParametersOptions.h:708``; section Basin Hopping
* ``eon:basin_hopping_options_t.significant_structure`` -- ``bool``, default ``true``; ``include/eon/ParametersOptions.h:709``; section Basin Hopping
* ``eon:basin_hopping_options_t.single_atom_displace`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:710``; section Basin Hopping
* ``eon:basin_hopping_options_t.displacement_algorithm`` -- ``std::string``, default ``"standard"``; ``include/eon/ParametersOptions.h:711``; section Basin Hopping
* ``eon:basin_hopping_options_t.displacement_distribution`` -- ``std::string``, default ``"uniform"``; ``include/eon/ParametersOptions.h:712``; section Basin Hopping
* ``eon:basin_hopping_options_t.swap_probability`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:713``; section Basin Hopping
* ``eon:basin_hopping_options_t.jump_max`` -- ``long``, default ``10``; ``include/eon/ParametersOptions.h:714``; section Basin Hopping
* ``eon:basin_hopping_options_t.jump_steps`` -- ``long``, default ``0``; ``include/eon/ParametersOptions.h:715``; section Basin Hopping
* ``eon:basin_hopping_options_t.adjust_displacement`` -- ``bool``, default ``true``; ``include/eon/ParametersOptions.h:716``; section Basin Hopping
* ``eon:basin_hopping_options_t.adjust_period`` -- ``long``, default ``10``; ``include/eon/ParametersOptions.h:717``; section Basin Hopping
* ``eon:basin_hopping_options_t.adjust_fraction`` -- ``double``, default ``0.05``; ``include/eon/ParametersOptions.h:718``; section Basin Hopping
* ``eon:basin_hopping_options_t.target_ratio`` -- ``double``, default ``0.5``; ``include/eon/ParametersOptions.h:719``; section Basin Hopping
* ``eon:basin_hopping_options_t.write_unique`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:720``; section Basin Hopping
* ``eon:basin_hopping_options_t.stop_energy`` -- ``double``, default ``-std::numeric_limits<double>::max()``; ``include/eon/ParametersOptions.h:721``; section Basin Hopping
* ``eon:global_optimization_options_t.move_method`` -- ``std::string``, default ``"md"``; ``include/eon/ParametersOptions.h:726``; section Global Optimization
* ``eon:global_optimization_options_t.decision_method`` -- ``std::string``, default ``"npew"``; ``include/eon/ParametersOptions.h:727``; section Global Optimization
* ``eon:global_optimization_options_t.steps`` -- ``long``, default ``10000``; ``include/eon/ParametersOptions.h:728``; section Global Optimization
* ``eon:global_optimization_options_t.beta`` -- ``double``, default ``1.05``; ``include/eon/ParametersOptions.h:729``; section Global Optimization
* ``eon:global_optimization_options_t.alpha`` -- ``double``, default ``1.02``; ``include/eon/ParametersOptions.h:730``; section Global Optimization
* ``eon:global_optimization_options_t.mdmin`` -- ``long``, default ``3``; ``include/eon/ParametersOptions.h:731``; section Global Optimization
* ``eon:global_optimization_options_t.target_energy`` -- ``double``, default ``-1.0e50``; ``include/eon/ParametersOptions.h:732``; section Global Optimization
* ``eon:monte_carlo_options_t.step_size`` -- ``double``, default ``0.005``; ``include/eon/ParametersOptions.h:737``; section Monte Carlo
* ``eon:monte_carlo_options_t.steps`` -- ``int``, default ``1000``; ``include/eon/ParametersOptions.h:738``; section Monte Carlo
* ``eon:bgsd_options_t.alpha`` -- ``double``, default ``10.0``; ``include/eon/ParametersOptions.h:743``; section BGSD
* ``eon:bgsd_options_t.beta`` -- ``double``, default ``0.2``; ``include/eon/ParametersOptions.h:744``; section BGSD
* ``eon:bgsd_options_t.gradient_finite_difference`` -- ``double``, default ``0.000001``; ``include/eon/ParametersOptions.h:745``; section BGSD
* ``eon:bgsd_options_t.h_force_convergence`` -- ``double``, default ``0.01``; ``include/eon/ParametersOptions.h:746``; section BGSD
* ``eon:bgsd_options_t.grad2energy_convergence`` -- ``double``, default ``0.000001``; ``include/eon/ParametersOptions.h:747``; section BGSD
* ``eon:bgsd_options_t.grad2force_convergence`` -- ``double``, default ``0.0001``; ``include/eon/ParametersOptions.h:748``; section BGSD
* ``eon:serve_options_t.host`` -- ``std::string``, default ``"localhost"``; ``include/eon/ParametersOptions.h:753``; section Serve
* ``eon:serve_options_t.port`` -- ``uint16_t``, default ``12345``; ``include/eon/ParametersOptions.h:754``; section Serve
* ``eon:serve_options_t.replicas`` -- ``size_t``, default ``1``; ``include/eon/ParametersOptions.h:755``; section Serve
* ``eon:serve_options_t.gateway_port`` -- ``uint16_t``, default ``0``; ``include/eon/ParametersOptions.h:756``; section Serve
* ``eon:serve_options_t.endpoints`` -- ``std::string``, default ``(no source default)``; ``include/eon/ParametersOptions.h:757``; section Serve
* ``eon:artn_options_t.push_step_size`` -- ``double``, default ``0.3``; ``include/eon/ParametersOptions.h:762``; section ARTn
* ``eon:artn_options_t.force_threshold`` -- ``double``, default ``0.05``; ``include/eon/ParametersOptions.h:763``; section ARTn
* ``eon:artn_options_t.max_iterations`` -- ``int``, default ``500``; ``include/eon/ParametersOptions.h:764``; section ARTn
* ``eon:artn_options_t.ninit`` -- ``int``, default ``-1``; ``include/eon/ParametersOptions.h:765``; section ARTn
* ``eon:artn_options_t.nperp_limitation`` -- ``std::string``, default ``"default"``; ``include/eon/ParametersOptions.h:770``; section ARTn
* ``eon:artn_options_t.nsmooth`` -- ``int``, default ``-1``; ``include/eon/ParametersOptions.h:773``; section ARTn
* ``eon:artn_options_t.filin`` -- ``std::string``, default ``""``; ``include/eon/ParametersOptions.h:780``; section ARTn
* ``eon:ira_options_t.distance_threshold`` -- ``double``, default ``0.3``; ``include/eon/ParametersOptions.h:790``; section IRA
* ``eon:ira_options_t.symmetry_threshold`` -- ``double``, default ``0.1``; ``include/eon/ParametersOptions.h:791``; section IRA
* ``eon:ira_options_t.use_pbc`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:792``; section IRA
* ``eon:debug_options_t.write_movies`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:797``; section Debug
* ``eon:debug_options_t.write_movies_interval`` -- ``long``, default ``1``; ``include/eon/ParametersOptions.h:798``; section Debug
* ``eon:debug_options_t.write_deprecated_outs`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:799``; section Debug
* ``eon:debug_options_t.estimate_neb_eigenvalues`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:800``; section Debug
* ``eon:debug_options_t.neb_mmf`` -- ``std::string``, default ``"dimer"``; ``include/eon/ParametersOptions.h:801``; section Debug
* ``eon:instanton_options_t.mode`` -- ``std::string``, default ``"splitting"``; ``include/eon/ParametersOptions.h:810``; section Instanton
* ``eon:instanton_options_t.reactant_filename`` -- ``std::string``, default ``"reactant.con"``; ``include/eon/ParametersOptions.h:811``; section Instanton
* ``eon:instanton_options_t.product_filename`` -- ``std::string``, default ``"product.con"``; ``include/eon/ParametersOptions.h:812``; section Instanton
* ``eon:instanton_options_t.initial_path`` -- ``std::string``, default ``""``; ``include/eon/ParametersOptions.h:815``; section Instanton
* ``eon:instanton_options_t.beads`` -- ``long``, default ``256``; ``include/eon/ParametersOptions.h:816``; section Instanton
* ``eon:instanton_options_t.beta_hbar_omega`` -- ``double``, default ``30.0``; ``include/eon/ParametersOptions.h:817``; section Instanton
* ``eon:instanton_options_t.max_iterations`` -- ``long``, default ``5000``; ``include/eon/ParametersOptions.h:818``; section Instanton
* ``eon:instanton_options_t.force_tolerance`` -- ``double``, default ``1e-3``; ``include/eon/ParametersOptions.h:819``; section Instanton
* ``eon:instanton_options_t.hessian_stride`` -- ``long``, default ``1``; ``include/eon/ParametersOptions.h:821``; section Instanton
* ``eon:instanton_options_t.saddle_filename`` -- ``std::string``, default ``"saddle.con"``; ``include/eon/ParametersOptions.h:823``; section Instanton
* ``eon:instanton_options_t.temperature`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:824``; section Instanton
* ``eon:instanton_options_t.temperatures`` -- ``std::vector<double>``, default ``(no source default)``; ``include/eon/ParametersOptions.h:827``; section Instanton
* ``eon:instanton_options_t.half_ring`` -- ``bool``, default ``true``; ``include/eon/ParametersOptions.h:830``; section Instanton
* ``eon:instanton_options_t.energy_shift`` -- ``double``, default ``0.0``; ``include/eon/ParametersOptions.h:831``; section Instanton
* ``eon:instanton_options_t.initial_hessians`` -- ``std::string``, default ``"saddle"``; ``include/eon/ParametersOptions.h:835``; section Instanton
* ``eon:instanton_options_t.bead_ladder`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:838``; section Instanton
* ``eon:instanton_options_t.hessian_final`` -- ``std::string``, default ``"recomputed"``; ``include/eon/ParametersOptions.h:840``; section Instanton
* ``eon:instanton_options_t.springs`` -- ``std::string``, default ``"trotter"``; ``include/eon/ParametersOptions.h:843``; section Instanton
* ``eon:instanton_options_t.pi_planes`` -- ``long``, default ``0``; ``include/eon/ParametersOptions.h:847``; section Instanton
* ``eon:instanton_options_t.pi_beads`` -- ``long``, default ``16``; ``include/eon/ParametersOptions.h:848``; section Instanton
* ``eon:instanton_options_t.pi_equilibration_steps`` -- ``long``, default ``500``; ``include/eon/ParametersOptions.h:849``; section Instanton
* ``eon:instanton_options_t.pi_sampling_steps`` -- ``long``, default ``2000``; ``include/eon/ParametersOptions.h:850``; section Instanton
* ``eon:instanton_options_t.pi_time_step`` -- ``double``, default ``0.5``; ``include/eon/ParametersOptions.h:851``; section Instanton
* ``eon:instanton_options_t.pi_thermostat`` -- ``std::string``, default ``"pile"``; ``include/eon/ParametersOptions.h:854``; section Instanton
* ``eon:instanton_options_t.pi_gle_file`` -- ``std::string``, default ``""``; ``include/eon/ParametersOptions.h:855``; section Instanton
* ``eon:instanton_options_t.pi_pile_tau`` -- ``double``, default ``100.0``; ``include/eon/ParametersOptions.h:856``; section Instanton
* ``eon:instanton_options_t.pi_pile_scale`` -- ``double``, default ``1.0``; ``include/eon/ParametersOptions.h:857``; section Instanton
* ``eon:instanton_options_t.pi_seed`` -- ``long``, default ``1``; ``include/eon/ParametersOptions.h:858``; section Instanton
* ``eon:instanton_options_t.pi_direction`` -- ``std::string``, default ``"mode"``; ``include/eon/ParametersOptions.h:861``; section Instanton
* ``eon:instanton_options_t.pi_reactant_extent`` -- ``double``, default ``0.5``; ``include/eon/ParametersOptions.h:864``; section Instanton
* ``eon:instanton_options_t.pi_recrossing_parents`` -- ``long``, default ``0``; ``include/eon/ParametersOptions.h:869``; section Instanton
* ``eon:instanton_options_t.pi_recrossing_children`` -- ``long``, default ``20``; ``include/eon/ParametersOptions.h:870``; section Instanton
* ``eon:instanton_options_t.pi_recrossing_time`` -- ``double``, default ``100.0``; ``include/eon/ParametersOptions.h:871``; section Instanton
* ``eon:instanton_options_t.pi_recrossing_spacing`` -- ``long``, default ``50``; ``include/eon/ParametersOptions.h:872``; section Instanton
* ``eon:oh_tst_options_t.reactant_filename`` -- ``std::string``, default ``"pos.con"``; ``include/eon/ParametersOptions.h:880``; section OH_TST
* ``eon:oh_tst_options_t.product_filename`` -- ``std::string``, default ``"product.con"``; ``include/eon/ParametersOptions.h:881``; section OH_TST
* ``eon:oh_tst_options_t.time_step`` -- ``double``, default ``1.0``; ``include/eon/ParametersOptions.h:882``; section OH_TST
* ``eon:oh_tst_options_t.equil_steps`` -- ``long``, default ``200``; ``include/eon/ParametersOptions.h:883``; section OH_TST
* ``eon:oh_tst_options_t.sample_steps`` -- ``long``, default ``800``; ``include/eon/ParametersOptions.h:884``; section OH_TST
* ``eon:oh_tst_options_t.max_planes`` -- ``long``, default ``200``; ``include/eon/ParametersOptions.h:885``; section OH_TST
* ``eon:oh_tst_options_t.plane_mass`` -- ``double``, default ``50.0``; ``include/eon/ParametersOptions.h:886``; section OH_TST
* ``eon:oh_tst_options_t.alpha_rot`` -- ``double``, default ``50.0``; ``include/eon/ParametersOptions.h:887``; section OH_TST
* ``eon:oh_tst_options_t.plane_time_step`` -- ``double``, default ``0.1``; ``include/eon/ParametersOptions.h:888``; section OH_TST
* ``eon:oh_tst_options_t.ds_max`` -- ``double``, default ``0.1``; ``include/eon/ParametersOptions.h:889``; section OH_TST
* ``eon:oh_tst_options_t.dtheta_max`` -- ``double``, default ``0.05``; ``include/eon/ParametersOptions.h:890``; section OH_TST
* ``eon:oh_tst_options_t.force_tol`` -- ``double``, default ``0.005``; ``include/eon/ParametersOptions.h:891``; section OH_TST
* ``eon:oh_tst_options_t.s_init`` -- ``double``, default ``0.05``; ``include/eon/ParametersOptions.h:892``; section OH_TST
* ``eon:oh_tst_options_t.reactant_md_steps`` -- ``long``, default ``20000``; ``include/eon/ParametersOptions.h:893``; section OH_TST
* ``eon:oh_tst_options_t.max_delta_a`` -- ``double``, default ``10.0``; ``include/eon/ParametersOptions.h:894``; section OH_TST
* ``eon:oh_tst_options_t.thermostat`` -- ``std::string``, default ``"andersen"``; ``include/eon/ParametersOptions.h:900``; section OH_TST
* ``eon:oh_tst_options_t.gle_a_file`` -- ``std::string``, default ``""``; ``include/eon/ParametersOptions.h:901``; section OH_TST
* ``eon:oh_tst_options_t.symmetry_products`` -- ``std::string``, default ``""``; ``include/eon/ParametersOptions.h:906``; section OH_TST
* ``eon:oh_tst_options_t.pmf_scan`` -- ``bool``, default ``false``; ``include/eon/ParametersOptions.h:912``; section OH_TST
* ``eon:oh_tst_options_t.scan_planes`` -- ``long``, default ``40``; ``include/eon/ParametersOptions.h:913``; section OH_TST
* ``rgmin:rgmin_abi_stamp_t.abi_major`` -- ``uint16_t``, default ``(no source default)``; ``include/rgmin.h:70``
* ``rgmin:rgmin_abi_stamp_t.abi_minor`` -- ``uint16_t``, default ``(no source default)``; ``include/rgmin.h:71``
* ``rgmin:rgmin_abi_stamp_t.layout_revision`` -- ``uint16_t``, default ``(no source default)``; ``include/rgmin.h:72``
* ``rgmin:rgmin_control_t.maxiter`` -- ``size_t``, default ``(no source default)``; ``include/rgmin.h:194``
* ``rgmin:rgmin_control_t.gtol`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:195``
* ``rgmin:rgmin_control_t.istep`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:196``
* ``rgmin:rgmin_control_t.memory`` -- ``size_t``, default ``(no source default)``; ``include/rgmin.h:197``
* ``rgmin:rgmin_control_t.maxmove`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:200``
* ``rgmin:rgmin_control_t.noise_eps`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:202``
* ``rgmin:rgmin_control_t.noise_c`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:204``
* ``rgmin:rgmin_report_t.value`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:218``
* ``rgmin:rgmin_report_t.steps`` -- ``size_t``, default ``(no source default)``; ``include/rgmin.h:219``
* ``rgmin:rgmin_report_t.grad_norm`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:220``
* ``rgmin:rgmin_report_t.stop`` -- ``rgmin_stop_t``, default ``(no source default)``; ``include/rgmin.h:222``
* ``rgmin:rgmin_exp_t.a`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:363``
* ``rgmin:rgmin_exp_t.c_stab`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:364``
* ``rgmin:rgmin_exp_t.mu`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:365``
* ``rgmin:rgmin_exp_t.r_nn`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:366``
* ``rgmin:rgmin_exp_t.r_cut`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:367``
* ``rgmin:rgmin_exp_t.length_x`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:368``
* ``rgmin:rgmin_exp_t.length_y`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:369``
* ``rgmin:rgmin_exp_t.length_z`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:370``
* ``rgmin:rgmin_exp_t.recalc_mu`` -- ``int32_t``, default ``(no source default)``; ``include/rgmin.h:371``
* ``rgmin:rgmin_bond_t.k`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:411``
* ``rgmin:rgmin_angle_t.k_theta`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:416``
* ``rgmin:rgmin_precon_t.struct_size`` -- ``uint32_t``, default ``(no source default)``; ``include/rgmin.h:441``
* ``rgmin:rgmin_precon_t.kind`` -- ``uint32_t``, default ``(no source default)``; ``include/rgmin.h:442``
* ``rgmin:rgmin_precon_t.natoms`` -- ``size_t``, default ``(no source default)``; ``include/rgmin.h:446``
* ``rgmin:rgmin_precon_t.nghost`` -- ``size_t``, default ``(no source default)``; ``include/rgmin.h:449``
* ``rgmin:rgmin_precon_t.npairs`` -- ``size_t``, default ``(no source default)``; ``include/rgmin.h:453``
* ``rgmin:rgmin_precon_t.nanchor`` -- ``size_t``, default ``(no source default)``; ``include/rgmin.h:456``
* ``rgmin:rgmin_precon_t.exp_a`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:457``
* ``rgmin:rgmin_precon_t.nbonds`` -- ``size_t``, default ``(no source default)``; ``include/rgmin.h:459``
* ``rgmin:rgmin_precon_t.nangles`` -- ``size_t``, default ``(no source default)``; ``include/rgmin.h:461``
* ``rgmin:rgmin_precon_t.dihedrals`` -- ``int32_t``, default ``(no source default)``; ``include/rgmin.h:462``
* ``rgmin:rgmin_precon_t.geometry_kind`` -- ``int32_t``, default ``(no source default)``; ``include/rgmin.h:463``
* ``rgmin:rgmin_scg_params_t.sigma0`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:1120``
* ``rgmin:rgmin_scg_params_t.lambda`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:1121``
* ``rgmin:rgmin_scg_params_t.lambda_limit`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:1122``
* ``rgmin:rgmin_scg_params_t.tol_sol`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:1123``
* ``rgmin:rgmin_scg_params_t.tol_func`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:1124``
* ``rgmin:rgmin_scg_params_t.conjugacy`` -- ``rgmin_conjugacy_t``, default ``(no source default)``; ``include/rgmin.h:1128``
* ``rgmin:rgmin_scg_options_t.step_tolerance`` -- ``int32_t``, default ``(no source default)``; ``include/rgmin.h:1171``
* ``rgmin:rgmin_rlbfgs_t.memory`` -- ``size_t``, default ``(no source default)``; ``include/rgmin.h:1187``; rgconf ``optimizer.LbfgsConfig.memory``; eOn ``lbfgs_t.memory``. History length in both. The rgmin record defaults to 4 pairs where rgconf defaults to 20.
* ``rgmin:rgmin_rlbfgs_t.cautious_slope`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:1188``; rgconf ``optimizer.LbfgsConfig.cautiousEpsilon``; eOn ``lbfgs_t.cautious_eps``. Factor on the gradient norm in the cautious curvature test. The defaults differ: rgmin uses 1e-4 while the schema and eOn use 1e-6. The rgmin test fixes the exponent at one, while rgconf also exposes it as cautiousAlpha.
* ``rgmin:rgmin_rlbfgs_t.armijo`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:1189``; rgconf ``unmapped``; eOn ``none``. Sufficient-decrease constant of the Riemannian line search. rgconf has no line search constant for this method.
* ``rgmin:rgmin_rlbfgs_t.backtrack`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:1190``; rgconf ``unmapped``; eOn ``none``. Factor applied to a rejected trial length. rgconf has no matching field.
* ``rgmin:rgmin_rlbfgs_t.linesearch_max`` -- ``size_t``, default ``(no source default)``; ``include/rgmin.h:1191``; rgconf ``unmapped``; eOn ``none``. Rejected trials allowed per iteration. The rgconf maxIterLineSearch field applies to the cg method only.
* ``rgmin:rgmin_rlbfgs_t.grad_ratio`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:1192``; rgconf ``unmapped``; eOn ``none``. Stop when the gradient norm falls below this fraction of the initial norm. rgconf convergence has no ratio criterion.
* ``rgmin:rgmin_eigen_params_t.kind`` -- ``int32_t``, default ``(no source default)``; ``include/rgmin.h:1234``
* ``rgmin:rgmin_eigen_params_t.nev`` -- ``uint32_t``, default ``(no source default)``; ``include/rgmin.h:1235``
* ``rgmin:rgmin_eigen_params_t.krylov`` -- ``uint32_t``, default ``(no source default)``; ``include/rgmin.h:1236``
* ``rgmin:rgmin_eigen_params_t.max_iter`` -- ``uint32_t``, default ``(no source default)``; ``include/rgmin.h:1237``
* ``rgmin:rgmin_eigen_params_t.tol`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:1238``
* ``rgmin:rgmin_lowest_mode_t.value`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:1246``
* ``rgmin:rgmin_lowest_mode_t.actions`` -- ``size_t``, default ``(no source default)``; ``include/rgmin.h:1247``
* ``rgmin:rgmin_eigen_options_t.degree`` -- ``uint32_t``, default ``(no source default)``; ``include/rgmin.h:1303``
* ``rgmin:rgmin_eigen_options_t.extra`` -- ``uint32_t``, default ``(no source default)``; ``include/rgmin.h:1305``
* ``rgmin:rgmin_eigenpair_t.value`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:1314``
* ``rgmin:rgmin_eigenpair_t.actions`` -- ``size_t``, default ``(no source default)``; ``include/rgmin.h:1315``
* ``rgmin:rgmin_eigenpair_ex_t.value`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:1341``
* ``rgmin:rgmin_eigenpair_ex_t.actions`` -- ``size_t``, default ``(no source default)``; ``include/rgmin.h:1342``
* ``rgmin:rgmin_eigenpair_ex_t.residual`` -- ``double``, default ``(no source default)``; ``include/rgmin.h:1343``
* ``rgmin:rgmin_eigenpair_ex_t.converged`` -- ``int32_t``, default ``(no source default)``; ``include/rgmin.h:1344``
* ``rgmin:rgmin_control_t.maxiter`` -- ``comment``, default ``100``; ``include/rgmin.h:206``; section control
* ``rgmin:rgmin_control_t.gtol`` -- ``comment``, default ``1e-5``; ``include/rgmin.h:206``; section control
* ``rgmin:rgmin_control_t.istep`` -- ``comment``, default ``1``; ``include/rgmin.h:206``; section control
* ``rgmin:rgmin_control_t.memory`` -- ``comment``, default ``0``; ``include/rgmin.h:206``; section control
* ``rgmin:rgmin_control_t.maxmove`` -- ``comment``, default ``0``; ``include/rgmin.h:207``; section control
* ``rgmin:rgmin_control_t.noise_eps`` -- ``comment``, default ``0``; ``include/rgmin.h:208``; section control
* ``rgmin:rgmin_control_t.noise_c`` -- ``comment``, default ``3``; ``include/rgmin.h:208``; section control
* ``rgsaddle:rgsaddle_version_t.major`` -- ``uint32_t``, default ``(no source default)``; ``include/rgsaddle.h:124``
* ``rgsaddle:rgsaddle_version_t.minor`` -- ``uint32_t``, default ``(no source default)``; ``include/rgsaddle.h:125``
* ``rgsaddle:rgsaddle_hyperplane_budget_t.version`` -- ``rgsaddle_version_t``, default ``(no source default)``; ``include/rgsaddle.h:232``
* ``rgsaddle:rgsaddle_hyperplane_budget_t.flags`` -- ``uint64_t``, default ``(no source default)``; ``include/rgsaddle.h:233``
* ``rgsaddle:rgsaddle_hyperplane_budget_t.thermal`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:234``
* ``rgsaddle:rgsaddle_hyperplane_budget_t.seed`` -- ``uint64_t``, default ``(no source default)``; ``include/rgsaddle.h:235``
* ``rgsaddle:rgsaddle_hyperplane_budget_t.thermalize`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:236``
* ``rgsaddle:rgsaddle_hyperplane_budget_t.stride`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:237``
* ``rgsaddle:rgsaddle_hyperplane_budget_t.samples`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:238``
* ``rgsaddle:rgsaddle_hyperplane_budget_t.lambda`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:239``
* ``rgsaddle:rgsaddle_hyperplane_budget_t.positions`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:240``
* ``rgsaddle:rgsaddle_hyperplane_observation_t.constraint_force`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:245``
* ``rgsaddle:rgsaddle_hyperplane_observation_t.thermodynamic_derivative`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:248``
* ``rgsaddle:rgsaddle_hyperplane_ti_config_t.version`` -- ``rgsaddle_version_t``, default ``(no source default)``; ``include/rgsaddle.h:259``
* ``rgsaddle:rgsaddle_hyperplane_ti_config_t.flags`` -- ``uint64_t``, default ``(no source default)``; ``include/rgsaddle.h:260``
* ``rgsaddle:rgsaddle_hyperplane_ti_config_t.thermal`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:261``
* ``rgsaddle:rgsaddle_hyperplane_ti_config_t.nodes`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:262``
* ``rgsaddle:rgsaddle_hyperplane_ti_config_t.thermalize`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:263``
* ``rgsaddle:rgsaddle_hyperplane_ti_config_t.stride`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:264``
* ``rgsaddle:rgsaddle_hyperplane_ti_config_t.samples`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:265``
* ``rgsaddle:rgsaddle_hyperplane_ti_config_t.blocks`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:266``
* ``rgsaddle:rgsaddle_hyperplane_ti_config_t.seed`` -- ``uint64_t``, default ``(no source default)``; ``include/rgsaddle.h:267``
* ``rgsaddle:rgsaddle_hyperplane_ti_result_t.free_energy`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:271``
* ``rgsaddle:rgsaddle_hyperplane_ti_result_t.error`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:272``
* ``rgsaddle:rgsaddle_hyperplane_ti_result_t.evaluations`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:273``
* ``rgsaddle:rgsaddle_surface_request_t.version`` -- ``rgsaddle_version_t``, default ``(no source default)``; ``include/rgsaddle.h:320``
* ``rgsaddle:rgsaddle_surface_request_t.flags`` -- ``uint64_t``, default ``(no source default)``; ``include/rgsaddle.h:321``
* ``rgsaddle:rgsaddle_surface_request_t.n_images`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:322``
* ``rgsaddle:rgsaddle_surface_request_t.n_atoms`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:323``
* ``rgsaddle:rgsaddle_surface_request_t.image`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:327``
* ``rgsaddle:rgsaddle_band_config_t.version`` -- ``rgsaddle_version_t``, default ``(no source default)``; ``include/rgsaddle.h:335``
* ``rgsaddle:rgsaddle_band_config_t.flags`` -- ``uint64_t``, default ``(no source default)``; ``include/rgsaddle.h:336``
* ``rgsaddle:rgsaddle_band_config_t.tangent`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:337``
* ``rgsaddle:rgsaddle_band_config_t.spring`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:338``
* ``rgsaddle:rgsaddle_band_config_t.projection`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:339``
* ``rgsaddle:rgsaddle_band_config_t.method`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:340``
* ``rgsaddle:rgsaddle_band_config_t.spring_k`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:341``
* ``rgsaddle:rgsaddle_band_config_t.ci_trigger_factor`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:345``
* ``rgsaddle:rgsaddle_band_config_t.ci_trigger_force`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:346``
* ``rgsaddle:rgsaddle_band_config_t.force_tol`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:349``
* ``rgsaddle:rgsaddle_band_config_t.max_move`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:350``
* ``rgsaddle:rgsaddle_band_config_t.memory`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:351``
* ``rgsaddle:rgsaddle_report_t.version`` -- ``rgsaddle_version_t``, default ``(no source default)``; ``include/rgsaddle.h:356``
* ``rgsaddle:rgsaddle_report_t.flags`` -- ``uint64_t``, default ``(no source default)``; ``include/rgsaddle.h:357``
* ``rgsaddle:rgsaddle_report_t.status`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:358``
* ``rgsaddle:rgsaddle_report_t.evaluations`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:364``
* ``rgsaddle:rgsaddle_report_t.max_force`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:365``
* ``rgsaddle:rgsaddle_report_t.ci_index`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:367``
* ``rgsaddle:rgsaddle_report_t.iteration`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:368``
* ``rgsaddle:rgsaddle_report_t.curvature`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:373``
* ``rgsaddle:rgsaddle_report_t.rotations`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:374``
* ``rgsaddle:rgsaddle_solid_surface_request_t.version`` -- ``rgsaddle_version_t``, default ``(no source default)``; ``include/rgsaddle.h:416``
* ``rgsaddle:rgsaddle_solid_surface_request_t.flags`` -- ``uint64_t``, default ``(no source default)``; ``include/rgsaddle.h:417``
* ``rgsaddle:rgsaddle_solid_surface_request_t.n_images`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:418``
* ``rgsaddle:rgsaddle_solid_surface_request_t.n_atoms`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:419``
* ``rgsaddle:rgsaddle_solid_surface_request_t.image`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:425``
* ``rgsaddle:rgsaddle_minmode_config_t.version`` -- ``rgsaddle_version_t``, default ``(no source default)``; ``include/rgsaddle.h:571``
* ``rgsaddle:rgsaddle_minmode_config_t.flags`` -- ``uint64_t``, default ``(no source default)``; ``include/rgsaddle.h:572``
* ``rgsaddle:rgsaddle_minmode_config_t.kind`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:573``
* ``rgsaddle:rgsaddle_minmode_config_t.method`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:574``
* ``rgsaddle:rgsaddle_minmode_config_t.dr`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:575``
* ``rgsaddle:rgsaddle_minmode_config_t.rotation_tol`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:576``
* ``rgsaddle:rgsaddle_minmode_config_t.max_rotations`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:577``
* ``rgsaddle:rgsaddle_minmode_config_t.krylov_dim`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:578``
* ``rgsaddle:rgsaddle_minmode_config_t.force_tol`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:579``
* ``rgsaddle:rgsaddle_minmode_config_t.max_move`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:580``
* ``rgsaddle:rgsaddle_minmode_config_t.rotation_angle_tol`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:588``
* ``rgsaddle:rgsaddle_minmode_config_t.difference`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:590``
* ``rgsaddle:rgsaddle_minmode_config_t.reserved`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:591``
* ``rgsaddle:rgsaddle_artn_config_t.version`` -- ``rgsaddle_version_t``, default ``(no source default)``; ``include/rgsaddle.h:600``; rgconf ``abi``; eOn ``none``. ABI record header, not a run parameter.
* ``rgsaddle:rgsaddle_artn_config_t.flags`` -- ``uint64_t``, default ``(no source default)``; ``include/rgsaddle.h:601``; rgconf ``abi``; eOn ``none``. Reserved ABI word that callers set to zero.
* ``rgsaddle:rgsaddle_artn_config_t.lanczos_start`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:602``; rgconf ``minmode.ArtnConfig.ninitPushSteps``; eOn ``artn_options_t.ninit``. Random-direction pushes before the first Lanczos solve. eOn uses -1 to defer to the pARTn default.
* ``rgsaddle:rgsaddle_artn_config_t.eigenvalue_threshold`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:603``; rgconf ``minmode.ArtnConfig.eigenvalueThreshold``; eOn ``none``. Eigenvalue below which activation starts, in eV per square Angstrom. The rgsaddle default is -0.01 and the schema default is -0.5. The eOn force_threshold is a force criterion, not this value.
* ``rgsaddle:rgsaddle_artn_config_t.basin_push`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:604``; rgconf ``minmode.ArtnConfig.pushStepSizeAngstrom``; eOn ``artn_options_t.push_step_size``. Length of each random-direction push in Angstrom. rgsaddle and rgconf default to 0.2 and eOn to 0.3.
* ``rgsaddle:rgsaddle_artn_config_t.basin_relaxations`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:605``; rgconf ``unmapped``; eOn ``none``. Perpendicular relaxation steps after a basin push. rgconf maxPerpRelaxIters is a single limit with no basin and activation split, and the eOn nperp_limitation string is only a loose relative.
* ``rgsaddle:rgsaddle_artn_config_t.activation_relaxations`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:606``; rgconf ``unmapped``; eOn ``none``. Perpendicular relaxation steps after an activation push. See basin_relaxations for why no field is named.
* ``rgsaddle:rgsaddle_artn_config_t.relaxation_step`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:607``; rgconf ``unmapped``; eOn ``none``. Scale on the projected gradient during relaxation. Neither rgconf nor eOn has this field.
* ``rgsaddle:rgsaddle_artn_config_t.lanczos_actions`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:608``; rgconf ``minmode.ArtnConfig.nlanczosSteps``; eOn ``none``. Most Lanczos Hessian actions per geometry. Both rgsaddle and rgconf default to 16. eOn has no matching option.
* ``rgsaddle:rgsaddle_artn_config_t.curvature_floor`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:609``; rgconf ``unmapped``; eOn ``none``. Lower bound on the absolute eigenvalue in the activation Newton step. Neither rgconf nor eOn has this field.
* ``rgsaddle:rgsaddle_index1_config_t.version`` -- ``rgsaddle_version_t``, default ``(no source default)``; ``include/rgsaddle.h:780``
* ``rgsaddle:rgsaddle_index1_config_t.flags`` -- ``uint64_t``, default ``(no source default)``; ``include/rgsaddle.h:781``
* ``rgsaddle:rgsaddle_index1_config_t.update`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:782``
* ``rgsaddle:rgsaddle_index1_config_t.mode`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:783``
* ``rgsaddle:rgsaddle_index1_config_t.trust_radius`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:785``
* ``rgsaddle:rgsaddle_index1_config_t.force_tol`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:786``
* ``rgsaddle:rgsaddle_index1_config_t.fd_dr`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:788``
* ``rgsaddle:rgsaddle_kappa_config_t.version`` -- ``rgsaddle_version_t``, default ``(no source default)``; ``include/rgsaddle.h:829``
* ``rgsaddle:rgsaddle_kappa_config_t.beta`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:830``
* ``rgsaddle:rgsaddle_kappa_config_t.tolerance`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:831``
* ``rgsaddle:rgsaddle_kappa_config_t.max_iterations`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:832``
* ``rgsaddle:rgsaddle_kappa_config_t.krylov_dimension`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:833``
* ``rgsaddle:rgsaddle_kappa_config_t.eigen_kind`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:834``
* ``rgsaddle:rgsaddle_kappa_report_t.version`` -- ``rgsaddle_version_t``, default ``(no source default)``; ``include/rgsaddle.h:838``
* ``rgsaddle:rgsaddle_kappa_report_t.kappa`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:839``
* ``rgsaddle:rgsaddle_kappa_report_t.tangent_curvature`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:840``
* ``rgsaddle:rgsaddle_kappa_report_t.gamma_parallel`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:841``
* ``rgsaddle:rgsaddle_kappa_report_t.gamma_perpendicular`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:842``
* ``rgsaddle:rgsaddle_kappa_report_t.residual`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:843``
* ``rgsaddle:rgsaddle_kappa_report_t.hessian_actions`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:844``
* ``rgsaddle:rgsaddle_kappa_report_t.tangent_dimension`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:845``
* ``rgsaddle:rgsaddle_irc_config_t.version`` -- ``rgsaddle_version_t``, default ``(no source default)``; ``include/rgsaddle.h:885``
* ``rgsaddle:rgsaddle_irc_config_t.flags`` -- ``uint64_t``, default ``(no source default)``; ``include/rgsaddle.h:886``
* ``rgsaddle:rgsaddle_irc_config_t.dx`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:887``
* ``rgsaddle:rgsaddle_irc_config_t.force_tol`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:888``
* ``rgsaddle:rgsaddle_irc_config_t.force_gate`` -- ``rgsaddle_force_gate_t``, default ``(no source default)``; ``include/rgsaddle.h:889``
* ``rgsaddle:rgsaddle_irc_config_t.max_move`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:890``
* ``rgsaddle:rgsaddle_irc_config_t.max_inner`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:891``
* ``rgsaddle:rgsaddle_irc_config_t.kind`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:892``
* ``rgsaddle:rgsaddle_irc_config_t.direction`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:893``
* ``rgsaddle:rgsaddle_sella_min_config_t.version`` -- ``rgsaddle_version_t``, default ``(no source default)``; ``include/rgsaddle.h:924``
* ``rgsaddle:rgsaddle_sella_min_config_t.flags`` -- ``uint64_t``, default ``(no source default)``; ``include/rgsaddle.h:925``
* ``rgsaddle:rgsaddle_sella_min_config_t.delta`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:926``
* ``rgsaddle:rgsaddle_sella_min_config_t.force_tol`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:927``
* ``rgsaddle:rgsaddle_sella_min_config_t.force_gate`` -- ``rgsaddle_force_gate_t``, default ``(no source default)``; ``include/rgsaddle.h:928``
* ``rgsaddle:rgsaddle_sella_saddle_config_t.version`` -- ``rgsaddle_version_t``, default ``(no source default)``; ``include/rgsaddle.h:982``
* ``rgsaddle:rgsaddle_sella_saddle_config_t.flags`` -- ``uint64_t``, default ``(no source default)``; ``include/rgsaddle.h:983``
* ``rgsaddle:rgsaddle_sella_saddle_config_t.delta`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:984``
* ``rgsaddle:rgsaddle_sella_saddle_config_t.force_tol`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:985``
* ``rgsaddle:rgsaddle_sella_saddle_config_t.force_gate`` -- ``rgsaddle_force_gate_t``, default ``(no source default)``; ``include/rgsaddle.h:986``
* ``rgsaddle:rgsaddle_sella_saddle_config_t.order`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:987``
* ``rgsaddle:rgsaddle_constraints_config_t.version`` -- ``rgsaddle_version_t``, default ``(no source default)``; ``include/rgsaddle.h:1055``
* ``rgsaddle:rgsaddle_constraints_config_t.flags`` -- ``uint64_t``, default ``(no source default)``; ``include/rgsaddle.h:1056``
* ``rgsaddle:rgsaddle_samd_config_t.version`` -- ``rgsaddle_version_t``, default ``(no source default)``; ``include/rgsaddle.h:1176``
* ``rgsaddle:rgsaddle_samd_config_t.flags`` -- ``uint64_t``, default ``(no source default)``; ``include/rgsaddle.h:1177``
* ``rgsaddle:rgsaddle_samd_config_t.dt`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:1178``
* ``rgsaddle:rgsaddle_samd_config_t.tau`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:1179``
* ``rgsaddle:rgsaddle_samd_config_t.t0`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:1180``
* ``rgsaddle:rgsaddle_samd_config_t.tf`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:1181``
* ``rgsaddle:rgsaddle_samd_config_t.ngen`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:1182``
* ``rgsaddle:rgsaddle_samd_config_t.exponential`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:1183``
* ``rgsaddle:rgsaddle_ocineb_config_t.version`` -- ``rgsaddle_version_t``, default ``(no source default)``; ``include/rgsaddle.h:1248``
* ``rgsaddle:rgsaddle_ocineb_config_t.flags`` -- ``uint64_t``, default ``(no source default)``; ``include/rgsaddle.h:1249``
* ``rgsaddle:rgsaddle_ocineb_config_t.trigger_factor`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:1250``
* ``rgsaddle:rgsaddle_ocineb_config_t.trigger_force`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:1251``
* ``rgsaddle:rgsaddle_ocineb_config_t.angle_tol`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:1252``
* ``rgsaddle:rgsaddle_ocineb_config_t.stability_count`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:1253``
* ``rgsaddle:rgsaddle_ocineb_config_t.max_mmf_steps`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:1254``
* ``rgsaddle:rgsaddle_ocineb_config_t.restore_unhelpful`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:1255``
* ``rgsaddle:rgsaddle_ocineb_config_t.reserved`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:1256``
* ``rgsaddle:rgsaddle_ocineb_report_t.version`` -- ``rgsaddle_version_t``, default ``(no source default)``; ``include/rgsaddle.h:1261``
* ``rgsaddle:rgsaddle_ocineb_report_t.flags`` -- ``uint64_t``, default ``(no source default)``; ``include/rgsaddle.h:1262``
* ``rgsaddle:rgsaddle_ocineb_report_t.status`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:1263``
* ``rgsaddle:rgsaddle_ocineb_report_t.phase`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:1264``
* ``rgsaddle:rgsaddle_ocineb_report_t.fell_back`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:1265``
* ``rgsaddle:rgsaddle_ocineb_report_t.evaluations`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:1266``
* ``rgsaddle:rgsaddle_ocineb_report_t.max_force`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:1267``
* ``rgsaddle:rgsaddle_ocineb_report_t.curvature`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:1268``
* ``rgsaddle:rgsaddle_ocineb_report_t.alignment`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:1269``
* ``rgsaddle:rgsaddle_ocineb_report_t.threshold`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:1270``
* ``rgsaddle:rgsaddle_ocineb_report_t.ci_index`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:1271``
* ``rgsaddle:rgsaddle_ocineb_report_t.iteration`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:1272``
* ``rgsaddle:rgsaddle_ocineb_report_t.rotations`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:1273``
* ``rgsaddle:rgsaddle_stencil_report_t.struct_size`` -- ``uint64_t``, default ``(no source default)``; ``include/rgsaddle.h:1508``
* ``rgsaddle:rgsaddle_stencil_report_t.status`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:1509``
* ``rgsaddle:rgsaddle_stencil_report_t.reserved`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:1510``
* ``rgsaddle:rgsaddle_stencil_report_t.max_force`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:1511``
* ``rgsaddle:rgsaddle_stencil_report_t.curvature`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:1512``
* ``rgsaddle:rgsaddle_stencil_report_t.iteration`` -- ``uint64_t``, default ``(no source default)``; ``include/rgsaddle.h:1513``
* ``rgsaddle:rgsaddle_stencil_report_t.evaluations`` -- ``uint64_t``, default ``(no source default)``; ``include/rgsaddle.h:1514``
* ``rgsaddle:rgsaddle_connect_config_t.version`` -- ``rgsaddle_version_t``, default ``(no source default)``; ``include/rgsaddle.h:1552``
* ``rgsaddle:rgsaddle_connect_config_t.flags`` -- ``uint64_t``, default ``(no source default)``; ``include/rgsaddle.h:1553``
* ``rgsaddle:rgsaddle_connect_config_t.force_tol`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:1554``
* ``rgsaddle:rgsaddle_connect_config_t.max_calls`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:1555``
* ``rgsaddle:rgsaddle_connect_config_t.quench_nodes`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:1556``
* ``rgsaddle:rgsaddle_connect_report_t.version`` -- ``rgsaddle_version_t``, default ``(no source default)``; ``include/rgsaddle.h:1561``
* ``rgsaddle:rgsaddle_connect_report_t.flags`` -- ``uint64_t``, default ``(no source default)``; ``include/rgsaddle.h:1562``
* ``rgsaddle:rgsaddle_connect_report_t.energy`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:1563``
* ``rgsaddle:rgsaddle_connect_report_t.force_norm`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:1564``
* ``rgsaddle:rgsaddle_connect_report_t.kind`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:1565``
* ``rgsaddle:rgsaddle_connect_report_t.hessian_index`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:1566``
* ``rgsaddle:rgsaddle_connect_report_t.evaluations`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:1567``
* ``rgsaddle:rgsaddle_indexk_config_t.version`` -- ``rgsaddle_version_t``, default ``(no source default)``; ``include/rgsaddle.h:1586``
* ``rgsaddle:rgsaddle_indexk_config_t.flags`` -- ``uint64_t``, default ``(no source default)``; ``include/rgsaddle.h:1587``
* ``rgsaddle:rgsaddle_indexk_config_t.index`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:1588``
* ``rgsaddle:rgsaddle_indexk_config_t.method`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:1589``
* ``rgsaddle:rgsaddle_indexk_config_t.dr`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:1590``
* ``rgsaddle:rgsaddle_indexk_config_t.rotation_tol`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:1591``
* ``rgsaddle:rgsaddle_indexk_config_t.max_rotations`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:1592``
* ``rgsaddle:rgsaddle_indexk_config_t.force_tol`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:1593``
* ``rgsaddle:rgsaddle_indexk_config_t.max_move`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:1594``
* ``rgsaddle:rgsaddle_indexk_config_t.residual_tol`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:1595``
* ``rgsaddle:rgsaddle_indexk_config_t.max_block_iterations`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:1596``
* ``rgsaddle:rgsaddle_saddle_check_t.version`` -- ``rgsaddle_version_t``, default ``(no source default)``; ``include/rgsaddle.h:1680``
* ``rgsaddle:rgsaddle_saddle_check_t.flags`` -- ``uint64_t``, default ``(no source default)``; ``include/rgsaddle.h:1681``
* ``rgsaddle:rgsaddle_saddle_check_t.block`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:1682``
* ``rgsaddle:rgsaddle_saddle_check_t.lowest`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:1683``
* ``rgsaddle:rgsaddle_saddle_check_t.max_actions`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:1684``
* ``rgsaddle:rgsaddle_saddle_check_t.difference`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:1685``
* ``rgsaddle:rgsaddle_saddle_check_t.dr`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:1686``
* ``rgsaddle:rgsaddle_saddle_check_t.residual_tol`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:1687``
* ``rgsaddle:rgsaddle_saddle_check_t.negative_tol`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:1688``
* ``rgsaddle:rgsaddle_saddle_check_t.seed`` -- ``uint64_t``, default ``(no source default)``; ``include/rgsaddle.h:1689``
* ``rgsaddle:rgsaddle_saddle_check_t.escape_attempts`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:1690``
* ``rgsaddle:rgsaddle_saddle_check_t.reserved`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:1691``
* ``rgsaddle:rgsaddle_saddle_check_t.escape_push`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:1692``
* ``rgsaddle:rgsaddle_saddle_index_t.version`` -- ``rgsaddle_version_t``, default ``(no source default)``; ``include/rgsaddle.h:1697``
* ``rgsaddle:rgsaddle_saddle_index_t.flags`` -- ``uint64_t``, default ``(no source default)``; ``include/rgsaddle.h:1698``
* ``rgsaddle:rgsaddle_saddle_index_t.certified`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:1701``
* ``rgsaddle:rgsaddle_saddle_index_t.index`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:1703``
* ``rgsaddle:rgsaddle_saddle_index_t.converged`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:1706``
* ``rgsaddle:rgsaddle_saddle_index_t.n_curvatures`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:1709``
* ``rgsaddle:rgsaddle_saddle_index_t.evaluations`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:1711``
* ``rgsaddle:rgsaddle_saddle_index_t.total_evaluations`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:1714``
* ``rgsaddle:rgsaddle_saddle_index_t.escapes`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:1716``
* ``rgsaddle:rgsaddle_growing_string_config_t.version`` -- ``rgsaddle_version_t``, default ``(no source default)``; ``include/rgsaddle.h:1802``; rgconf ``abi``; eOn ``none``. ABI record header, not a run parameter.
* ``rgsaddle:rgsaddle_growing_string_config_t.flags`` -- ``uint64_t``, default ``(no source default)``; ``include/rgsaddle.h:1803``; rgconf ``abi``; eOn ``none``. Reserved ABI word.
* ``rgsaddle:rgsaddle_growing_string_config_t.band`` -- ``rgsaddle_band_config_t``, default ``(no source default)``; ``include/rgsaddle.h:1804``; rgconf ``band.BandConfig``; eOn ``none``. Nested band configuration. rgconf carries the same group as BandConfig, and eOn spreads it over several fields.
* ``rgsaddle:rgsaddle_growing_string_config_t.n_images`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:1805``; rgconf ``band.BandConfig.imageCount``; eOn ``neb_options_t.image_count``. Total image count including both endpoints in rgsaddle and rgconf. eOn counts intermediate images only.
* ``rgsaddle:rgsaddle_growing_string_config_t.frontier_tol`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:1806``; rgconf ``band.BandConfig.growingStringFrontierTol``; eOn ``none``. Perpendicular-force threshold for adding a node. The rgsaddle default is 0.2 and the schema default is 0.1. The eOn sidpp_frontier_tol belongs to the IDPP path growth, which is a different method.
* ``rgsaddle:rgsaddle_growing_string_config_t.min_steps_per_node`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:1807``; rgconf ``unmapped``; eOn ``none``. Least relaxation steps at the current fragment size before a frontier may add a node. No rgconf or eOn field.
* ``rgsaddle:rgsaddle_growing_string_config_t.max_steps_per_node`` -- ``int64_t``, default ``(no source default)``; ``include/rgsaddle.h:1808``; rgconf ``unmapped``; eOn ``none``. Cap on relaxation steps at the current fragment size, where zero selects the default cap. No rgconf or eOn field.
* ``rgsaddle:rgsaddle_growing_string_config_t.join_tol`` -- ``double``, default ``(no source default)``; ``include/rgsaddle.h:1809``; rgconf ``unmapped``; eOn ``none``. Frontier distance at which the two fragments join early, where -1 disables the early join. No rgconf or eOn field.
* ``rgsaddle:rgsaddle_growing_string_config_t.reparametrization`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:1810``; rgconf ``unmapped``; eOn ``none``. Spline kind used to redistribute nodes. The eOn sidpp_reparam is a boolean for IDPP growth and does not choose a spline.
* ``rgsaddle:rgsaddle_growing_string_config_t.force_gate`` -- ``int32_t``, default ``(no source default)``; ``include/rgsaddle.h:1811``; rgconf ``convergence.ConvergenceConfig.norm``; eOn ``optimizer_options_t.convergence_metric``. Norm used for the frontier test and the reported force. rgsaddle offers L2, Linf and max-atom, defaulting to Linf, while the rgconf ForceNorm also has the rms forms.
* ``rgpot:LJConfig.u0`` -- ``double``, default ``1.0``; ``CppCore/rgpot/LennardJones/LJPot.hpp:37``
* ``rgpot:LJConfig.cutoff`` -- ``double``, default ``15.0``; ``CppCore/rgpot/LennardJones/LJPot.hpp:38``
* ``rgpot:LJConfig.psi`` -- ``double``, default ``1.0``; ``CppCore/rgpot/LennardJones/LJPot.hpp:39``
* ``rgpot:LJConfig.switch_width`` -- ``double``, default ``0.0``; ``CppCore/rgpot/LennardJones/LJPot.hpp:43``
* ``rgpot:MetatomicConfig.model_path`` -- ``std::string``, default ``(no source default)``; ``CppCore/rgpot/MetatomicPot/MetatomicConfig.hpp:13``
* ``rgpot:MetatomicConfig.device`` -- ``std::string``, default ``(no source default)``; ``CppCore/rgpot/MetatomicPot/MetatomicConfig.hpp:14``
* ``rgpot:MetatomicConfig.length_unit`` -- ``std::string``, default ``"angstrom"``; ``CppCore/rgpot/MetatomicPot/MetatomicConfig.hpp:15``
* ``rgpot:MetatomicConfig.extensions_directory`` -- ``std::string``, default ``(no source default)``; ``CppCore/rgpot/MetatomicPot/MetatomicConfig.hpp:16``
* ``rgpot:MetatomicConfig.check_consistency`` -- ``bool``, default ``false``; ``CppCore/rgpot/MetatomicPot/MetatomicConfig.hpp:17``
* ``rgpot:MetatomicConfig.uncertainty_threshold`` -- ``double``, default ``-1.0``; ``CppCore/rgpot/MetatomicPot/MetatomicConfig.hpp:18``
* ``rgpot:MetatomicConfig.dtype_override`` -- ``std::string``, default ``(no source default)``; ``CppCore/rgpot/MetatomicPot/MetatomicConfig.hpp:19``
* ``rgpot:MetatomicConfig.random_rotation`` -- ``bool``, default ``false``; ``CppCore/rgpot/MetatomicPot/MetatomicConfig.hpp:20``
* ``rgpot:MetatomicConfig.n_symmetry_rotations`` -- ``long``, default ``0``; ``CppCore/rgpot/MetatomicPot/MetatomicConfig.hpp:21``
* ``rgpot:MetatomicConfig.so3_probe_scatter`` -- ``bool``, default ``false``; ``CppCore/rgpot/MetatomicPot/MetatomicConfig.hpp:22``
* ``rgpot:MetatomicConfig.torch_determinism`` -- ``TorchDeterminismPolicy``, default ``TorchDeterminismPolicy::Fast``; ``CppCore/rgpot/MetatomicPot/MetatomicConfig.hpp:23``
* ``rgpot:MetatomicConfig.engine_path`` -- ``std::string``, default ``(no source default)``; ``CppCore/rgpot/MetatomicPot/MetatomicConfig.hpp:25``
* ``rgpot:MetatomicConfig.task_name`` -- ``std::string``, default ``(no source default)``; ``CppCore/rgpot/MetatomicPot/MetatomicConfig.hpp:27``
* ``rgpot:MetatomicConfig.charge`` -- ``int``, default ``0``; ``CppCore/rgpot/MetatomicPot/MetatomicConfig.hpp:29``
* ``rgpot:MetatomicConfig.spin`` -- ``int``, default ``1``; ``CppCore/rgpot/MetatomicPot/MetatomicConfig.hpp:32``
* ``rgpot:MetatomicConfig.requested_inputs`` -- ``*``, default ``(no source default)``; ``CppCore/rgpot/MetatomicPot/MetatomicConfig.hpp:34``
* ``rgpot:MetatomicConfig.attach_system_extras`` -- ``bool``, default ``false``; ``CppCore/rgpot/MetatomicPot/MetatomicConfig.hpp:36``
* ``cpmdc:CPMDCResult.ok`` -- ``int``, default ``(no source default)``; ``include/cpmdc.h:42``
* ``cpmdc:CPMDCResult.energy_h`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:44``
* ``cpmdc:CPMDCEnergyComponents.valid`` -- ``int``, default ``(no source default)``; ``include/cpmdc.h:59``
* ``cpmdc:CPMDCEnergyComponents.etot`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:61``
* ``cpmdc:CPMDCEnergyComponents.ekin`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:63``
* ``cpmdc:CPMDCEnergyComponents.epseu`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:65``
* ``cpmdc:CPMDCEnergyComponents.enl`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:67``
* ``cpmdc:CPMDCEnergyComponents.eht`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:69``
* ``cpmdc:CPMDCEnergyComponents.ehep`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:71``
* ``cpmdc:CPMDCEnergyComponents.ehee`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:73``
* ``cpmdc:CPMDCEnergyComponents.ehii`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:75``
* ``cpmdc:CPMDCEnergyComponents.exc`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:77``
* ``cpmdc:CPMDCEnergyComponents.vxc`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:79``
* ``cpmdc:CPMDCEnergyComponents.egc`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:81``
* ``cpmdc:CPMDCEnergyComponents.esr`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:83``
* ``cpmdc:CPMDCEnergyComponents.eeig`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:85``
* ``cpmdc:CPMDCEnergyComponents.eband`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:87``
* ``cpmdc:CPMDCEnergyComponents.entropy`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:89``
* ``cpmdc:CPMDCEnergyComponents.eself`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:91``
* ``cpmdc:CPMDCEnergyComponents.ecnstr`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:93``
* ``cpmdc:CPMDCEnergyComponents.amu`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:95``
* ``cpmdc:CPMDCEnergyComponents.ebogo`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:97``
* ``cpmdc:CPMDCEnergyComponents.eext`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:99``
* ``cpmdc:CPMDCEnergyComponents.etddft`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:101``
* ``cpmdc:CPMDCEnergyComponents.ehsic`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:103``
* ``cpmdc:CPMDCEnergyComponents.erestr`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:105``
* ``cpmdc:CPMDCEnergyComponents.eefield`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:107``
* ``cpmdc:CPMDCChargeIntegrals.valid`` -- ``int``, default ``(no source default)``; ``include/cpmdc.h:115``
* ``cpmdc:CPMDCChargeIntegrals.csumg`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:117``
* ``cpmdc:CPMDCChargeIntegrals.csumr`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:119``
* ``cpmdc:CPMDCChargeIntegrals.csums`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:121``
* ``cpmdc:CPMDCChargeIntegrals.csumsabs`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:123``
* ``cpmdc:CPMDCMultiStateEnergies.valid`` -- ``int``, default ``(no source default)``; ``include/cpmdc.h:134``
* ``cpmdc:CPMDCMultiStateEnergies.count`` -- ``size_t``, default ``(no source default)``; ``include/cpmdc.h:136``
* ``cpmdc:CPMDCMDTrajectoryRow.valid`` -- ``int``, default ``(no source default)``; ``include/cpmdc.h:151``
* ``cpmdc:CPMDCMDTrajectoryRow.count`` -- ``size_t``, default ``(no source default)``; ``include/cpmdc.h:153``
* ``cpmdc:CPMDCPropertySnapshot.valid`` -- ``int``, default ``(no source default)``; ``include/cpmdc.h:169``
* ``cpmdc:CPMDCPropertySnapshot.hessian_count`` -- ``size_t``, default ``(no source default)``; ``include/cpmdc.h:171``
* ``cpmdc:CPMDCPropertySnapshot.dipole_count`` -- ``size_t``, default ``(no source default)``; ``include/cpmdc.h:175``
* ``cpmdc:CPMDCPropertySnapshot.polarizability_count`` -- ``size_t``, default ``(no source default)``; ``include/cpmdc.h:179``
* ``cpmdc:CPMDCStressTensor.valid`` -- ``int``, default ``(no source default)``; ``include/cpmdc.h:195``
* ``cpmdc:CPMDCRankSpread.valid`` -- ``int``, default ``(no source default)``; ``include/cpmdc.h:210``
* ``cpmdc:CPMDCRankSpread.ranks`` -- ``int``, default ``(no source default)``; ``include/cpmdc.h:212``
* ``cpmdc:CPMDCRankSpread.energy_h`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:214``
* ``cpmdc:CPMDCRankSpread.gradient_h_bohr`` -- ``double``, default ``(no source default)``; ``include/cpmdc.h:216``
* ``cpmdc:ForceInput.pos`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:19``
* ``cpmdc:ForceInput.atmnrs`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:20``
* ``cpmdc:ForceInput.box`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:21``
* ``cpmdc:ForceInput.lengthUnit`` -- ``Text``, default ``"angstrom"``; ``schema/Potentials.capnp:22``
* ``cpmdc:ForceInput.energyUnit`` -- ``Text``, default ``"eV"``; ``schema/Potentials.capnp:23``
* ``cpmdc:ForceInput.hasCharge`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:24``
* ``cpmdc:ForceInput.charge`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:25``
* ``cpmdc:ForceInput.hasMultiplicity`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:26``
* ``cpmdc:ForceInput.multiplicity`` -- ``Int32``, default ``1``; ``schema/Potentials.capnp:27``
* ``cpmdc:PotentialResult.energy`` -- ``Float64``, default ``(no source default)``; ``schema/Potentials.capnp:33``
* ``cpmdc:PotentialResult.forces`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:34``
* ``cpmdc:PotentialResult.hessian`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:35``
* ``cpmdc:PotentialResult.dipole`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:36``
* ``cpmdc:PotentialResult.quadrupole`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:37``
* ``cpmdc:PotentialResult.optimizedPos`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:38``
* ``cpmdc:PotentialResult.frequencies`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:39``
* ``cpmdc:PotentialResult.intensities`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:40``
* ``cpmdc:PotentialResult.stress`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:41``
* ``cpmdc:PotentialResult.polarizability`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:42``
* ``cpmdc:PotentialResult.gradient`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:43``
* ``cpmdc:PotentialResult.normalModes`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:44``
* ``cpmdc:PotentialResult.zeroPointEnergy`` -- ``Float64``, default ``(no source default)``; ``schema/Potentials.capnp:45``
* ``cpmdc:PotentialResult.thermalEnergy`` -- ``Float64``, default ``(no source default)``; ``schema/Potentials.capnp:46``
* ``cpmdc:PotentialResult.thermalEnthalpy`` -- ``Float64``, default ``(no source default)``; ``schema/Potentials.capnp:47``
* ``cpmdc:PotentialResult.entropy`` -- ``Float64``, default ``(no source default)``; ``schema/Potentials.capnp:48``
* ``cpmdc:PotentialResult.heatCapacityCv`` -- ``Float64``, default ``(no source default)``; ``schema/Potentials.capnp:49``
* ``cpmdc:PotentialResult.projectedFrequencies`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:50``
* ``cpmdc:PotentialResult.projectedIntensities`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:51``
* ``cpmdc:PotentialResult.energyComponents`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:53``
* ``cpmdc:PotentialResult.componentsValid`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:54``
* ``cpmdc:PotentialResult.chargeIntegrals`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:55``
* ``cpmdc:PotentialResult.chargeValid`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:56``
* ``cpmdc:PotentialResult.multiStateEnergies`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:57``
* ``cpmdc:PotentialResult.multiStateValid`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:58``
* ``cpmdc:PotentialResult.mdTrajectoryRow`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:59``
* ``cpmdc:PotentialResult.mdTrajectoryValid`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:60``
* ``cpmdc:PotentialResult.embedMdPropsSkipped`` -- ``Bool``, default ``true``; ``schema/Potentials.capnp:61``
* ``cpmdc:Capabilities.backendName`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:73``
* ``cpmdc:Capabilities.backendVersion`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:74``
* ``cpmdc:Capabilities.abiVersion`` -- ``Int32``, default ``(no source default)``; ``schema/Potentials.capnp:75``
* ``cpmdc:Capabilities.available`` -- ``Bool``, default ``(no source default)``; ``schema/Potentials.capnp:76``
* ``cpmdc:Capabilities.operations`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:77``
* ``cpmdc:Capabilities.loweredCommonFields`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:78``
* ``cpmdc:Capabilities.configKinds`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:79``
* ``cpmdc:Capabilities.schemaVersion`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:80``
* ``cpmdc:Capabilities.protocolFamily`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:81``
* ``cpmdc:Capabilities.protocolMajor`` -- ``UInt16``, default ``(no source default)``; ``schema/Potentials.capnp:82``
* ``cpmdc:Capabilities.protocolMinor`` -- ``UInt16``, default ``(no source default)``; ``schema/Potentials.capnp:83``
* ``cpmdc:Capabilities.schemaId`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:84``
* ``cpmdc:Capabilities.bridgeAbiMajor`` -- ``UInt16``, default ``(no source default)``; ``schema/Potentials.capnp:85``
* ``cpmdc:Capabilities.bridgeAbiMinor`` -- ``UInt16``, default ``(no source default)``; ``schema/Potentials.capnp:86``
* ``cpmdc:Capabilities.bridgeLayout`` -- ``UInt32``, default ``(no source default)``; ``schema/Potentials.capnp:87``
* ``cpmdc:Capabilities.dlpackMajor`` -- ``UInt16``, default ``(no source default)``; ``schema/Potentials.capnp:88``
* ``cpmdc:Capabilities.dlpackMinor`` -- ``UInt16``, default ``(no source default)``; ``schema/Potentials.capnp:89``
* ``cpmdc:Capabilities.bridgeFeatures`` -- ``UInt64``, default ``(no source default)``; ``schema/Potentials.capnp:90``
* ``cpmdc:NWChemDirective.keyword`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:112``
* ``cpmdc:NWChemDirective.args`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:113``
* ``cpmdc:NWChemGenericStanza.name`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:117``
* ``cpmdc:NWChemGenericStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:118``
* ``cpmdc:NWChemSetDirective.key`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:122``
* ``cpmdc:NWChemSetDirective.value`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:123``
* ``cpmdc:NWChemSetDirective.valueType`` -- ``ValueType``, default ``auto``; ``schema/Potentials.capnp:124``
* ``cpmdc:NWChemSetDirective.values`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:125``
* ``cpmdc:NWChemDftSmearing.sigmaHartree`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:137``
* ``cpmdc:NWChemDftSmearing.mode`` -- ``Mode``, default ``fixsz``; ``schema/Potentials.capnp:138``
* ``cpmdc:NWChemDftGridSpec.quality`` -- ``Quality``, default ``unspecified``; ``schema/Potentials.capnp:149``
* ``cpmdc:NWChemDftGridSpec.radial`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:150``
* ``cpmdc:NWChemDftGridSpec.angular`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:151``
* ``cpmdc:NWChemDftStanza.xc`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:165``
* ``cpmdc:NWChemDftStanza.direct`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:166``
* ``cpmdc:NWChemDftStanza.smearing`` -- ``NWChemDftSmearing``, default ``(no source default)``; ``schema/Potentials.capnp:167``
* ``cpmdc:NWChemDftStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:169``
* ``cpmdc:NWChemDftStanza.iterations`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:170``
* ``cpmdc:NWChemDftStanza.grid`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:171``
* ``cpmdc:NWChemDftStanza.energyConv`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:173``
* ``cpmdc:NWChemDftStanza.densityConv`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:174``
* ``cpmdc:NWChemDftStanza.gradientConv`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:175``
* ``cpmdc:NWChemDftStanza.odft`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:177``
* ``cpmdc:NWChemDftStanza.diis`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:178``
* ``cpmdc:NWChemDftStanza.nfock`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:179``
* ``cpmdc:NWChemDftStanza.levelShift`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:180``
* ``cpmdc:NWChemDftStanza.vectorsInput`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:181``
* ``cpmdc:NWChemDftStanza.vectorsOutput`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:182``
* ``cpmdc:NWChemDftStanza.gridSpec`` -- ``NWChemDftGridSpec``, default ``(no source default)``; ``schema/Potentials.capnp:183``
* ``cpmdc:NWChemDftStanza.disp`` -- ``NWChemDftDisp``, default ``(no source default)``; ``schema/Potentials.capnp:184``
* ``cpmdc:NWChemDftStanza.cdft`` -- ``NWChemCdftSpec``, default ``(no source default)``; ``schema/Potentials.capnp:185``
* ``cpmdc:NWChemDftDisp.enabled`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:191``
* ``cpmdc:NWChemDftDisp.vdw`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:192``
* ``cpmdc:NWChemDftDisp.s6`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:193``
* ``cpmdc:NWChemDftDisp.s8`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:194``
* ``cpmdc:NWChemDftDisp.sr6`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:195``
* ``cpmdc:NWChemDftDisp.alpha`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:196``
* ``cpmdc:NWChemRelativisticStanza.method`` -- ``Method``, default ``none``; ``schema/Potentials.capnp:202``
* ``cpmdc:NWChemRelativisticStanza.spinOrbit`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:203``
* ``cpmdc:NWChemRelativisticStanza.atomicScf`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:204``
* ``cpmdc:NWChemRelativisticStanza.cutoff`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:205``
* ``cpmdc:NWChemRelativisticStanza.dkOrder`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:206``
* ``cpmdc:NWChemRelativisticStanza.dkModifier`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:207``
* ``cpmdc:NWChemRelativisticStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:208``
* ``cpmdc:NWChemCosmoStanza.dielec`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:220``
* ``cpmdc:NWChemCosmoStanza.solvent`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:221``
* ``cpmdc:NWChemCosmoStanza.rsolv`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:222``
* ``cpmdc:NWChemCosmoStanza.radiusScheme`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:223``
* ``cpmdc:NWChemCosmoStanza.radii`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:224``
* ``cpmdc:NWChemCosmoStanza.iscren`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:225``
* ``cpmdc:NWChemCosmoStanza.minbem`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:226``
* ``cpmdc:NWChemCosmoStanza.lineq`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:227``
* ``cpmdc:NWChemCosmoStanza.doCosmoSmd`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:228``
* ``cpmdc:NWChemCosmoStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:229``
* ``cpmdc:NWChemSmdStanza.solvent`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:235``
* ``cpmdc:NWChemSmdStanza.sola`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:236``
* ``cpmdc:NWChemSmdStanza.solb`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:237``
* ``cpmdc:NWChemSmdStanza.soln`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:238``
* ``cpmdc:NWChemSmdStanza.solg`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:239``
* ``cpmdc:NWChemSmdStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:240``
* ``cpmdc:NWChemConstraint.kind`` -- ``Kind``, default ``(no source default)``; ``schema/Potentials.capnp:246``
* ``cpmdc:NWChemConstraint.atoms`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:247``
* ``cpmdc:NWChemConstraint.value`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:248``
* ``cpmdc:NWChemConstraintsStanza.clear`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:259``
* ``cpmdc:NWChemConstraintsStanza.constraints`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:260``
* ``cpmdc:NWChemConstraintsStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:261``
* ``cpmdc:NWChemIsotope.atom`` -- ``UInt32``, default ``(no source default)``; ``schema/Potentials.capnp:267``
* ``cpmdc:NWChemIsotope.mass`` -- ``Float64``, default ``(no source default)``; ``schema/Potentials.capnp:268``
* ``cpmdc:NWChemVibStanza.temperatures`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:272``
* ``cpmdc:NWChemVibStanza.pressure`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:273``
* ``cpmdc:NWChemVibStanza.reuse`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:274``
* ``cpmdc:NWChemVibStanza.animate`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:275``
* ``cpmdc:NWChemVibStanza.masses`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:276``
* ``cpmdc:NWChemVibStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:277``
* ``cpmdc:NWChemBqCharge.x`` -- ``Float64``, default ``(no source default)``; ``schema/Potentials.capnp:283``
* ``cpmdc:NWChemBqCharge.y`` -- ``Float64``, default ``(no source default)``; ``schema/Potentials.capnp:284``
* ``cpmdc:NWChemBqCharge.z`` -- ``Float64``, default ``(no source default)``; ``schema/Potentials.capnp:285``
* ``cpmdc:NWChemBqCharge.q`` -- ``Float64``, default ``(no source default)``; ``schema/Potentials.capnp:286``
* ``cpmdc:NWChemBqStanza.units`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:290``
* ``cpmdc:NWChemBqStanza.charges`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:291``
* ``cpmdc:NWChemBqStanza.loadFile`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:292``
* ``cpmdc:NWChemBqStanza.forces`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:293``
* ``cpmdc:NWChemBqStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:294``
* ``cpmdc:NWChemModuleStanza.name`` -- ``NWChemModuleName``, default ``custom``; ``schema/Potentials.capnp:389``
* ``cpmdc:NWChemModuleStanza.customName`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:390``
* ``cpmdc:NWChemModuleStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:391``
* ``cpmdc:NWChemPseudopotentialEntry.element`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:395``
* ``cpmdc:NWChemPseudopotentialEntry.libraryType`` -- ``LibraryType``, default ``library``; ``schema/Potentials.capnp:396``
* ``cpmdc:NWChemPseudopotentialEntry.libraryName`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:397``
* ``cpmdc:NWChemPseudopotentialEntry.allElements`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:398``
* ``cpmdc:NWChemPseudopotentialSpinRule.channel`` -- ``Channel``, default ``up``; ``schema/Potentials.capnp:416``
* ``cpmdc:NWChemPseudopotentialSpinRule.angularMomentum`` -- ``AngularMomentum``, default ``s``; ``schema/Potentials.capnp:417``
* ``cpmdc:NWChemPseudopotentialSpinRule.scale`` -- ``Float64``, default ``1.0``; ``schema/Potentials.capnp:418``
* ``cpmdc:NWChemPseudopotentialSpinRule.ionIndices`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:419``
* ``cpmdc:NWChemPseudopotentialSpinRule.hasMagneticQuantumNumber`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:420``
* ``cpmdc:NWChemPseudopotentialSpinRule.magneticQuantumNumber`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:421``
* ``cpmdc:NWChemPseudopotentialUtermRule.angularMomentum`` -- ``AngularMomentum``, default ``s``; ``schema/Potentials.capnp:437``
* ``cpmdc:NWChemPseudopotentialUtermRule.uScale`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:438``
* ``cpmdc:NWChemPseudopotentialUtermRule.jScale`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:439``
* ``cpmdc:NWChemPseudopotentialUtermRule.ionIndices`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:440``
* ``cpmdc:NWChemPseudopotentialStanza.entries`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:456``
* ``cpmdc:NWChemPseudopotentialStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:457``
* ``cpmdc:NWChemPseudopotentialStanza.pspSpin`` -- ``NWChemPseudopotentialSpinMode``, default ``unspecified``; ``schema/Potentials.capnp:458``
* ``cpmdc:NWChemPseudopotentialStanza.spinRules`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:459``
* ``cpmdc:NWChemPseudopotentialStanza.semicoreSmall`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:460``
* ``cpmdc:NWChemPseudopotentialStanza.uterm`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:461``
* ``cpmdc:NWChemPseudopotentialStanza.utermRules`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:462``
* ``cpmdc:NWChemPseudopotentialStanza.blockName`` -- ``NWChemPseudopotentialBlockName``, default ``pseudopotentials``; ``schema/Potentials.capnp:463``
* ``cpmdc:NWChemKVector.x`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:467``
* ``cpmdc:NWChemKVector.y`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:468``
* ``cpmdc:NWChemKVector.z`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:469``
* ``cpmdc:NWChemKVector.weight`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:470``
* ``cpmdc:NWChemBrillouinZoneStanza.zoneName`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:474``
* ``cpmdc:NWChemBrillouinZoneStanza.kVectors`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:475``
* ``cpmdc:NWChemBrillouinZoneStanza.maxKpointsPrint`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:476``
* ``cpmdc:NWChemBrillouinZoneStanza.monkhorstPackX`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:477``
* ``cpmdc:NWChemBrillouinZoneStanza.monkhorstPackY`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:478``
* ``cpmdc:NWChemBrillouinZoneStanza.monkhorstPackZ`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:479``
* ``cpmdc:NWChemBrillouinZoneStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:480``
* ``cpmdc:NWChemBrillouinZoneStanza.zoneStructureName`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:481``
* ``cpmdc:NWChemBrillouinZoneStanza.zoneFftName`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:482``
* ``cpmdc:NWChemBrillouinZoneStanza.tetrahedronGridX`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:483``
* ``cpmdc:NWChemBrillouinZoneStanza.tetrahedronGridY`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:484``
* ``cpmdc:NWChemBrillouinZoneStanza.tetrahedronGridZ`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:485``
* ``cpmdc:NWChemBrillouinZoneStanza.tetrahedronZoneName`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:486``
* ``cpmdc:NWChemBrillouinZoneStanza.dosGridX`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:487``
* ``cpmdc:NWChemBrillouinZoneStanza.dosGridY`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:488``
* ``cpmdc:NWChemBrillouinZoneStanza.dosGridZ`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:489``
* ``cpmdc:NWChemBrillouinZoneStanza.dosGridZoneName`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:490``
* ``cpmdc:NWChemBrillouinZoneStanza.dosFftGridX`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:491``
* ``cpmdc:NWChemBrillouinZoneStanza.dosFftGridY`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:492``
* ``cpmdc:NWChemBrillouinZoneStanza.dosFftGridZ`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:493``
* ``cpmdc:NWChemBrillouinZoneStanza.dosFftGridZoneName`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:494``
* ``cpmdc:NWChemSimulationCellStanza.cellName`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:505``
* ``cpmdc:NWChemSimulationCellStanza.boundaryConditions`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:506``
* ``cpmdc:NWChemSimulationCellStanza.latticeVectorsBohr`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:507``
* ``cpmdc:NWChemSimulationCellStanza.ngridX`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:508``
* ``cpmdc:NWChemSimulationCellStanza.ngridY`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:509``
* ``cpmdc:NWChemSimulationCellStanza.ngridZ`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:510``
* ``cpmdc:NWChemSimulationCellStanza.ngridSmallX`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:511``
* ``cpmdc:NWChemSimulationCellStanza.ngridSmallY`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:512``
* ``cpmdc:NWChemSimulationCellStanza.ngridSmallZ`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:513``
* ``cpmdc:NWChemSimulationCellStanza.boxDeltaBohr`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:514``
* ``cpmdc:NWChemSimulationCellStanza.boxOrient`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:515``
* ``cpmdc:NWChemSimulationCellStanza.boxDifferentLengths`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:516``
* ``cpmdc:NWChemSimulationCellStanza.latticeKind`` -- ``NWChemSimulationCellLatticeKind``, default ``unspecified``; ``schema/Potentials.capnp:517``
* ``cpmdc:NWChemSimulationCellStanza.latticeLengthBohr`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:518``
* ``cpmdc:NWChemSimulationCellStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:519``
* ``cpmdc:NWChemNwpwStanza.energyCutoff`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:671``
* ``cpmdc:NWChemNwpwStanza.wavefunctionCutoff`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:672``
* ``cpmdc:NWChemNwpwStanza.ewaldRcut`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:673``
* ``cpmdc:NWChemNwpwStanza.ewaldNcut`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:674``
* ``cpmdc:NWChemNwpwStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:675``
* ``cpmdc:NWChemNwpwStanza.cellName`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:676``
* ``cpmdc:NWChemNwpwStanza.inputWavefunctionFilename`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:677``
* ``cpmdc:NWChemNwpwStanza.outputWavefunctionFilename`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:678``
* ``cpmdc:NWChemNwpwStanza.fakeMass`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:679``
* ``cpmdc:NWChemNwpwStanza.timeStep`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:680``
* ``cpmdc:NWChemNwpwStanza.loopStart`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:681``
* ``cpmdc:NWChemNwpwStanza.loopEnd`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:682``
* ``cpmdc:NWChemNwpwStanza.toleranceEnergy`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:683``
* ``cpmdc:NWChemNwpwStanza.toleranceDensity`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:684``
* ``cpmdc:NWChemNwpwStanza.toleranceGradient`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:685``
* ``cpmdc:NWChemNwpwStanza.exchangeCorrelation`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:686``
* ``cpmdc:NWChemNwpwStanza.balanceMode`` -- ``NWChemNwpwBalanceMode``, default ``unspecified``; ``schema/Potentials.capnp:687``
* ``cpmdc:NWChemNwpwStanza.boStepStart`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:688``
* ``cpmdc:NWChemNwpwStanza.boStepEnd`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:689``
* ``cpmdc:NWChemNwpwStanza.boTimeStep`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:690``
* ``cpmdc:NWChemNwpwStanza.boAlgorithm`` -- ``NWChemNwpwBoAlgorithm``, default ``unspecified``; ``schema/Potentials.capnp:691``
* ``cpmdc:NWChemNwpwStanza.boFakeMass`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:692``
* ``cpmdc:NWChemNwpwStanza.scalingFirst`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:693``
* ``cpmdc:NWChemNwpwStanza.scalingSecond`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:694``
* ``cpmdc:NWChemNwpwStanza.npFftProcesses`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:695``
* ``cpmdc:NWChemNwpwStanza.npOrbitalProcesses`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:696``
* ``cpmdc:NWChemNwpwStanza.npKspaceProcesses`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:697``
* ``cpmdc:NWChemNwpwStanza.spinOrbit`` -- ``NWChemNwpwToggle``, default ``unspecified``; ``schema/Potentials.capnp:698``
* ``cpmdc:NWChemNwpwStanza.parallelIo`` -- ``NWChemNwpwToggle``, default ``unspecified``; ``schema/Potentials.capnp:699``
* ``cpmdc:NWChemNwpwStanza.xyzFilename`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:700``
* ``cpmdc:NWChemNwpwStanza.ionMotionFilename`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:701``
* ``cpmdc:NWChemNwpwStanza.electronMotionFilename`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:702``
* ``cpmdc:NWChemNwpwStanza.hamiltonianMotionFilename`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:703``
* ``cpmdc:NWChemNwpwStanza.orbitalMotionFilename`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:704``
* ``cpmdc:NWChemNwpwStanza.eigenvalueMotionFilename`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:705``
* ``cpmdc:NWChemNwpwStanza.fractionalOrbitalsStart`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:706``
* ``cpmdc:NWChemNwpwStanza.fractionalOrbitalsEnd`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:707``
* ``cpmdc:NWChemNwpwStanza.smearTemperature`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:708``
* ``cpmdc:NWChemNwpwStanza.smearAlpha`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:709``
* ``cpmdc:NWChemNwpwStanza.smearType`` -- ``NWChemNwpwSmearType``, default ``unspecified``; ``schema/Potentials.capnp:710``
* ``cpmdc:NWChemNwpwStanza.virtualOrbitalsStart`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:711``
* ``cpmdc:NWChemNwpwStanza.virtualOrbitalsEnd`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:712``
* ``cpmdc:NWChemNwpwStanza.lcaoMode`` -- ``NWChemNwpwLcaoMode``, default ``unspecified``; ``schema/Potentials.capnp:713``
* ``cpmdc:NWChemNwpwStanza.ewaldGridX`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:714``
* ``cpmdc:NWChemNwpwStanza.ewaldGridY`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:715``
* ``cpmdc:NWChemNwpwStanza.ewaldGridZ`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:716``
* ``cpmdc:NWChemNwpwStanza.noseHoover`` -- ``NWChemNwpwToggle``, default ``unspecified``; ``schema/Potentials.capnp:717``
* ``cpmdc:NWChemNwpwStanza.noseRestart`` -- ``NWChemNwpwToggle``, default ``unspecified``; ``schema/Potentials.capnp:718``
* ``cpmdc:NWChemNwpwStanza.noseElectronPeriod`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:719``
* ``cpmdc:NWChemNwpwStanza.noseElectronTemperature`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:720``
* ``cpmdc:NWChemNwpwStanza.noseIonPeriod`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:721``
* ``cpmdc:NWChemNwpwStanza.noseIonTemperature`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:722``
* ``cpmdc:NWChemNwpwStanza.noseElectronChainLength`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:723``
* ``cpmdc:NWChemNwpwStanza.noseIonChainLength`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:724``
* ``cpmdc:NWChemNwpwStanza.atomEfield`` -- ``NWChemNwpwToggle``, default ``unspecified``; ``schema/Potentials.capnp:725``
* ``cpmdc:NWChemNwpwStanza.atomEfieldGradient`` -- ``NWChemNwpwToggle``, default ``unspecified``; ``schema/Potentials.capnp:726``
* ``cpmdc:NWChemNwpwStanza.mulliken`` -- ``NWChemNwpwToggle``, default ``unspecified``; ``schema/Potentials.capnp:727``
* ``cpmdc:NWChemNwpwStanza.mullikenKawai`` -- ``NWChemNwpwToggle``, default ``unspecified``; ``schema/Potentials.capnp:728``
* ``cpmdc:NWChemNwpwStanza.periodicDipole`` -- ``NWChemNwpwToggle``, default ``unspecified``; ``schema/Potentials.capnp:729``
* ``cpmdc:NWChemNwpwStanza.electricField`` -- ``NWChemNwpwToggle``, default ``unspecified``; ``schema/Potentials.capnp:730``
* ``cpmdc:NWChemNwpwStanza.electricFieldX`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:731``
* ``cpmdc:NWChemNwpwStanza.electricFieldY`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:732``
* ``cpmdc:NWChemNwpwStanza.electricFieldZ`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:733``
* ``cpmdc:NWChemNwpwStanza.electricFieldCenterSet`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:734``
* ``cpmdc:NWChemNwpwStanza.electricFieldCenterX`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:735``
* ``cpmdc:NWChemNwpwStanza.electricFieldCenterY`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:736``
* ``cpmdc:NWChemNwpwStanza.electricFieldCenterZ`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:737``
* ``cpmdc:NWChemNwpwStanza.electricFieldType`` -- ``NWChemNwpwEfieldType``, default ``unspecified``; ``schema/Potentials.capnp:738``
* ``cpmdc:NWChemNwpwStanza.smoothCutoff`` -- ``NWChemNwpwToggle``, default ``unspecified``; ``schema/Potentials.capnp:739``
* ``cpmdc:NWChemNwpwStanza.smoothCutoffAfac`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:740``
* ``cpmdc:NWChemNwpwStanza.smoothCutoffSigma`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:741``
* ``cpmdc:NWChemNwpwStanza.cutoffBootWavefunction`` -- ``NWChemNwpwToggle``, default ``unspecified``; ``schema/Potentials.capnp:742``
* ``cpmdc:NWChemNwpwStanza.fastErf`` -- ``NWChemNwpwToggle``, default ``unspecified``; ``schema/Potentials.capnp:743``
* ``cpmdc:NWChemNwpwStanza.dipoleMotion`` -- ``NWChemNwpwToggle``, default ``unspecified``; ``schema/Potentials.capnp:744``
* ``cpmdc:NWChemNwpwStanza.dipoleMotionFilename`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:745``
* ``cpmdc:NWChemNwpwStanza.rhoUseSymmetry`` -- ``NWChemNwpwToggle``, default ``unspecified``; ``schema/Potentials.capnp:746``
* ``cpmdc:NWChemNwpwStanza.fmm`` -- ``NWChemNwpwToggle``, default ``unspecified``; ``schema/Potentials.capnp:747``
* ``cpmdc:NWChemNwpwStanza.fmmLmax`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:748``
* ``cpmdc:NWChemNwpwStanza.fmmLongRange`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:749``
* ``cpmdc:NWChemNwpwStanza.born`` -- ``NWChemNwpwToggle``, default ``unspecified``; ``schema/Potentials.capnp:750``
* ``cpmdc:NWChemNwpwStanza.bornDielectric`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:751``
* ``cpmdc:NWChemNwpwStanza.bornRelax`` -- ``NWChemNwpwToggle``, default ``unspecified``; ``schema/Potentials.capnp:752``
* ``cpmdc:NWChemNwpwStanza.bornVRadiiAngstrom`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:753``
* ``cpmdc:NWChemNwpwStanza.cpmdProperties`` -- ``NWChemNwpwToggle``, default ``unspecified``; ``schema/Potentials.capnp:754``
* ``cpmdc:NWChemNwpwStanza.useGridComparison`` -- ``NWChemNwpwToggle``, default ``unspecified``; ``schema/Potentials.capnp:755``
* ``cpmdc:NWChemNwpwStanza.director`` -- ``NWChemNwpwToggle``, default ``unspecified``; ``schema/Potentials.capnp:756``
* ``cpmdc:NWChemNwpwStanza.directorFilename`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:757``
* ``cpmdc:NWChemNwpwStanza.cellExpandX`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:758``
* ``cpmdc:NWChemNwpwStanza.cellExpandY`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:759``
* ``cpmdc:NWChemNwpwStanza.cellExpandZ`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:760``
* ``cpmdc:NWChemNwpwStanza.mapping`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:761``
* ``cpmdc:NWChemNwpwStanza.rotation`` -- ``NWChemNwpwToggle``, default ``unspecified``; ``schema/Potentials.capnp:762``
* ``cpmdc:NWChemNwpwStanza.lmaxMultipole`` -- ``Int32``, default ``-1``; ``schema/Potentials.capnp:763``
* ``cpmdc:NWChemNwpwStanza.fei`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:764``
* ``cpmdc:NWChemNwpwStanza.feiFilename`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:765``
* ``cpmdc:NWChemNwpwStanza.initialVelocitiesTemperature`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:766``
* ``cpmdc:NWChemNwpwStanza.initialVelocitiesSeed`` -- ``Int32``, default ``-1``; ``schema/Potentials.capnp:767``
* ``cpmdc:NWChemNwpwStanza.makeHmass2`` -- ``NWChemNwpwToggle``, default ``unspecified``; ``schema/Potentials.capnp:768``
* ``cpmdc:NWChemNwpwStanza.translateVectorSet`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:769``
* ``cpmdc:NWChemNwpwStanza.translateVectorX`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:770``
* ``cpmdc:NWChemNwpwStanza.translateVectorY`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:771``
* ``cpmdc:NWChemNwpwStanza.translateVectorZ`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:772``
* ``cpmdc:NWChemNwpwStanza.translateGeometryName`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:773``
* ``cpmdc:NWChemNwpwStanza.translateReorder`` -- ``NWChemNwpwToggle``, default ``unspecified``; ``schema/Potentials.capnp:774``
* ``cpmdc:NWChemNwpwStanza.socketType`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:775``
* ``cpmdc:NWChemNwpwStanza.socketIp`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:776``
* ``cpmdc:NWChemNwpwStanza.apcSet`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:777``
* ``cpmdc:NWChemNwpwStanza.apcGc`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:778``
* ``cpmdc:NWChemNwpwStanza.apcGamma`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:779``
* ``cpmdc:NWChemNwpwStanza.translation`` -- ``NWChemNwpwToggle``, default ``unspecified``; ``schema/Potentials.capnp:780``
* ``cpmdc:NWChemNwpwStanza.minimizer`` -- ``NWChemNwpwMinimizer``, default ``unspecified``; ``schema/Potentials.capnp:781``
* ``cpmdc:NWChemNwpwStanza.ksAlgorithm`` -- ``NWChemNwpwKsAlgorithm``, default ``unspecified``; ``schema/Potentials.capnp:782``
* ``cpmdc:NWChemNwpwStanza.scfAlgorithm`` -- ``NWChemNwpwScfAlgorithm``, default ``unspecified``; ``schema/Potentials.capnp:783``
* ``cpmdc:NWChemNwpwStanza.precondition`` -- ``NWChemNwpwToggle``, default ``unspecified``; ``schema/Potentials.capnp:784``
* ``cpmdc:NWChemNwpwStanza.kerkerG0Set`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:785``
* ``cpmdc:NWChemNwpwStanza.kerkerG0`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:786``
* ``cpmdc:NWChemNwpwStanza.ksAlphaSet`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:787``
* ``cpmdc:NWChemNwpwStanza.ksAlpha`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:788``
* ``cpmdc:NWChemNwpwStanza.ksMaxitOrbSet`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:789``
* ``cpmdc:NWChemNwpwStanza.ksMaxitOrb`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:790``
* ``cpmdc:NWChemNwpwStanza.ksMaxitOrbsSet`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:791``
* ``cpmdc:NWChemNwpwStanza.ksMaxitOrbs`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:792``
* ``cpmdc:NWChemNwpwStanza.diisHistoriesSet`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:793``
* ``cpmdc:NWChemNwpwStanza.diisHistories`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:794``
* ``cpmdc:NWChemNwpwStanza.oneElectronGuessSet`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:795``
* ``cpmdc:NWChemNwpwStanza.oneElectronGuessItIn`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:796``
* ``cpmdc:NWChemNwpwStanza.oneElectronGuessItOut`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:797``
* ``cpmdc:NWChemNwpwStanza.oneElectronGuessItOrtho`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:798``
* ``cpmdc:NWChemNwpwStanza.vfieldFilenames`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:799``
* ``cpmdc:NWChemNwpwStanza.singlePrecisionHfx`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:800``
* ``cpmdc:NWChemNwpwStanza.dosAlphaSet`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:801``
* ``cpmdc:NWChemNwpwStanza.dosAlpha`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:802``
* ``cpmdc:NWChemNwpwStanza.dosNpointsSet`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:803``
* ``cpmdc:NWChemNwpwStanza.dosNpoints`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:804``
* ``cpmdc:NWChemNwpwStanza.dosEminSet`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:805``
* ``cpmdc:NWChemNwpwStanza.dosEmin`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:806``
* ``cpmdc:NWChemNwpwStanza.dosEmaxSet`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:807``
* ``cpmdc:NWChemNwpwStanza.dosEmax`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:808``
* ``cpmdc:NWChemNwpwStanza.dosFilename`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:809``
* ``cpmdc:NWChemNwpwStanza.geometryOptimize`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:810``
* ``cpmdc:NWChemNwpwStanza.auxiliaryPotentials`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:811``
* ``cpmdc:NWChemNwpwStanza.multiplicity`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:812``
* ``cpmdc:NWChemNwpwStanza.spinMode`` -- ``NWChemNwpwSpinMode``, default ``unspecified``; ``schema/Potentials.capnp:813``
* ``cpmdc:NWChemNwpwStanza.allowTranslation`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:814``
* ``cpmdc:NWChemNwpwStanza.cutoffWavefunction`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:815``
* ``cpmdc:NWChemNwpwStanza.cutoffEnergy`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:816``
* ``cpmdc:NWChemNwpwStanza.mcStepStart`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:817``
* ``cpmdc:NWChemNwpwStanza.mcStepEnd`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:818``
* ``cpmdc:NWChemNwpwStanza.etMovecsA`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:819``
* ``cpmdc:NWChemNwpwStanza.etMovecsB`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:820``
* ``cpmdc:NWChemNwpwStanza.etIonA`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:821``
* ``cpmdc:NWChemNwpwStanza.etIonB`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:822``
* ``cpmdc:NWChemNwpwStanza.temperatureIon`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:823``
* ``cpmdc:NWChemNwpwStanza.temperatureIonPeriod`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:824``
* ``cpmdc:NWChemNwpwStanza.temperatureElectron`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:825``
* ``cpmdc:NWChemNwpwStanza.temperatureElectronPeriod`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:826``
* ``cpmdc:NWChemNwpwStanza.temperatureRestart`` -- ``NWChemNwpwToggle``, default ``unspecified``; ``schema/Potentials.capnp:827``
* ``cpmdc:NWChemNwpwStanza.temperatureIonChainLength`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:828``
* ``cpmdc:NWChemNwpwStanza.temperatureElectronChainLength`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:829``
* ``cpmdc:NWChemNwpwStanza.mappingAlias`` -- ``NWChemNwpwMappingAlias``, default ``unspecified``; ``schema/Potentials.capnp:830``
* ``cpmdc:NWChemNwpwStanza.virtualAliasSet`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:831``
* ``cpmdc:NWChemNwpwStanza.virtualAliasStart`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:832``
* ``cpmdc:NWChemNwpwStanza.virtualAliasEnd`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:833``
* ``cpmdc:NWChemNwpwStanza.boTimeStepSet`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:834``
* ``cpmdc:NWChemNwpwStanza.boFakeMassSet`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:835``
* ``cpmdc:NWChemNwpwStanza.scalingSet`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:836``
* ``cpmdc:NWChemNwpwStanza.npDimensionsSet`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:837``
* ``cpmdc:NWChemNwpwStanza.tolerancesSet`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:838``
* ``cpmdc:NWChemNwpwStanza.mappingSet`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:839``
* ``cpmdc:NWChemNwpwStanza.dosSet`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:840``
* ``cpmdc:NWChemNwpwStanza.lcaoMask`` -- ``NWChemNwpwToggle``, default ``unspecified``; ``schema/Potentials.capnp:841``
* ``cpmdc:NWChemNwpwStanza.lcaoMaskUpOrbitals`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:842``
* ``cpmdc:NWChemNwpwStanza.lcaoMaskDownOrbitals`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:843``
* ``cpmdc:NWChemNwpwStanza.occupations`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:844``
* ``cpmdc:NWChemNwpwStanza.occupationStates`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:845``
* ``cpmdc:NWChemNwpwStanza.extraOrbitals`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:846``
* ``cpmdc:NWChemNwpwStanza.scalingAtomIndices`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:847``
* ``cpmdc:NWChemScfConvergence.mode`` -- ``Mode``, default ``unspecified``; ``schema/Potentials.capnp:852``
* ``cpmdc:NWChemScfSemidirect.enabled`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:870``
* ``cpmdc:NWChemScfSemidirect.filesize`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:871``
* ``cpmdc:NWChemScfSemidirect.memsize`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:872``
* ``cpmdc:NWChemScfStanza.vectorsInput`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:879``
* ``cpmdc:NWChemScfStanza.vectorsOutput`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:880``
* ``cpmdc:NWChemScfStanza.maxiter`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:881``
* ``cpmdc:NWChemScfStanza.thresh`` -- ``Float64``, default ``0``; ``schema/Potentials.capnp:882``
* ``cpmdc:NWChemScfStanza.tol2e`` -- ``Float64``, default ``0``; ``schema/Potentials.capnp:883``
* ``cpmdc:NWChemScfStanza.noprint`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:884``
* ``cpmdc:NWChemScfStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:885``
* ``cpmdc:NWChemScfStanza.wavefunctionType`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:889``
* ``cpmdc:NWChemScfStanza.nopen`` -- ``Int32``, default ``-1``; ``schema/Potentials.capnp:891``
* ``cpmdc:NWChemScfStanza.diis`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:892``
* ``cpmdc:NWChemScfStanza.diisBas`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:893``
* ``cpmdc:NWChemScfStanza.maxsub`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:894``
* ``cpmdc:NWChemScfStanza.lock`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:895``
* ``cpmdc:NWChemScfStanza.adapt`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:896``
* ``cpmdc:NWChemScfStanza.noscf`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:897``
* ``cpmdc:NWChemScfStanza.convergence`` -- ``NWChemScfConvergence``, default ``(no source default)``; ``schema/Potentials.capnp:898``
* ``cpmdc:NWChemScfStanza.semidirect`` -- ``NWChemScfSemidirect``, default ``(no source default)``; ``schema/Potentials.capnp:899``
* ``cpmdc:NWChemCcsdStanza.maxiter`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:905``
* ``cpmdc:NWChemCcsdStanza.thresh`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:906``
* ``cpmdc:NWChemCcsdStanza.tol2e`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:907``
* ``cpmdc:NWChemCcsdStanza.iprt`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:908``
* ``cpmdc:NWChemCcsdStanza.maxDiis`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:909``
* ``cpmdc:NWChemCcsdStanza.frozenCore`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:910``
* ``cpmdc:NWChemCcsdStanza.frozenVirtual`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:911``
* ``cpmdc:NWChemCcsdStanza.useDisk`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:912``
* ``cpmdc:NWChemCcsdStanza.sameSpinScale`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:913``
* ``cpmdc:NWChemCcsdStanza.oppositeSpinScale`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:914``
* ``cpmdc:NWChemCcsdStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:915``
* ``cpmdc:NWChemCcsdStanza.printLevel`` -- ``NWChemPrintLevel``, default ``unspecified``; ``schema/Potentials.capnp:916``
* ``cpmdc:NWChemCcsdStanza.printItems`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:917``
* ``cpmdc:NWChemCcsdStanza.noPrintItems`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:918``
* ``cpmdc:NWChemCcsdStanza.doa`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:919``
* ``cpmdc:NWChemCcsdStanza.dob`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:920``
* ``cpmdc:NWChemCcsdStanza.dog`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:921``
* ``cpmdc:NWChemCcsdStanza.doh`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:922``
* ``cpmdc:NWChemCcsdStanza.dojk`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:923``
* ``cpmdc:NWChemCcsdStanza.dos`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:924``
* ``cpmdc:NWChemCcsdStanza.dod`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:925``
* ``cpmdc:NWChemCcsdStanza.useTriplesDriverNonblocking`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:926``
* ``cpmdc:NWChemCcsdStanza.useCcsdOpenmp`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:927``
* ``cpmdc:NWChemCcsdStanza.useTriplesDriverOpenmp`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:928``
* ``cpmdc:NWChemCcsdStanza.useTriplesDriverOffload`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:929``
* ``cpmdc:NWChemTceStanza.method`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:935``
* ``cpmdc:NWChemTceStanza.model`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:936``
* ``cpmdc:NWChemTceStanza.model2e`` -- ``NWChemTceTwoElectronStorage``, default ``unspecified``; ``schema/Potentials.capnp:937``
* ``cpmdc:NWChemTceStanza.perturbative`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:938``
* ``cpmdc:NWChemTceStanza.ccsdVariant`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:939``
* ``cpmdc:NWChemTceStanza.noTriplesSingles`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:940``
* ``cpmdc:NWChemTceStanza.reference`` -- ``NWChemTceReference``, default ``unspecified``; ``schema/Potentials.capnp:941``
* ``cpmdc:NWChemTceStanza.frozenCore`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:942``
* ``cpmdc:NWChemTceStanza.frozenVirtual`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:943``
* ``cpmdc:NWChemTceStanza.thresh`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:944``
* ``cpmdc:NWChemTceStanza.levelShift`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:945``
* ``cpmdc:NWChemTceStanza.leftLevelShift`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:946``
* ``cpmdc:NWChemTceStanza.levelShift2Alpha`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:947``
* ``cpmdc:NWChemTceStanza.levelShift2Beta`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:948``
* ``cpmdc:NWChemTceStanza.levelShift3Alpha`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:949``
* ``cpmdc:NWChemTceStanza.levelShift3Beta`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:950``
* ``cpmdc:NWChemTceStanza.maxiter`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:951``
* ``cpmdc:NWChemTceStanza.ioAlgorithm`` -- ``NWChemTceIoAlgorithm``, default ``unspecified``; ``schema/Potentials.capnp:952``
* ``cpmdc:NWChemTceStanza.diis`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:953``
* ``cpmdc:NWChemTceStanza.diis2`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:954``
* ``cpmdc:NWChemTceStanza.diis3`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:955``
* ``cpmdc:NWChemTceStanza.eomSolver`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:956``
* ``cpmdc:NWChemTceStanza.hbarDimension`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:957``
* ``cpmdc:NWChemTceStanza.nroots`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:958``
* ``cpmdc:NWChemTceStanza.target`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:959``
* ``cpmdc:NWChemTceStanza.targetSymmetry`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:960``
* ``cpmdc:NWChemTceStanza.symmetry`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:961``
* ``cpmdc:NWChemTceStanza.densityMatrix`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:962``
* ``cpmdc:NWChemTceStanza.densityMatrixFile`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:963``
* ``cpmdc:NWChemTceStanza.left`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:964``
* ``cpmdc:NWChemTceStanza.multipole`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:965``
* ``cpmdc:NWChemTceStanza.fragment`` -- ``Int32``, default ``-1``; ``schema/Potentials.capnp:966``
* ``cpmdc:NWChemTceStanza.recomputeFock`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:967``
* ``cpmdc:NWChemTceStanza.activeOccupiedAlpha`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:968``
* ``cpmdc:NWChemTceStanza.activeOccupiedBeta`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:969``
* ``cpmdc:NWChemTceStanza.activeVirtualAlpha`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:970``
* ``cpmdc:NWChemTceStanza.activeVirtualBeta`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:971``
* ``cpmdc:NWChemTceStanza.activeOccupied`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:972``
* ``cpmdc:NWChemTceStanza.activeUnoccupied`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:973``
* ``cpmdc:NWChemTceStanza.activeEnergyMin`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:974``
* ``cpmdc:NWChemTceStanza.activeEnergyMax`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:975``
* ``cpmdc:NWChemTceStanza.activeExcitationLevel`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:976``
* ``cpmdc:NWChemTceStanza.maxDiff`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:977``
* ``cpmdc:NWChemTceStanza.atomicTileSize`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:978``
* ``cpmdc:NWChemTceStanza.split`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:979``
* ``cpmdc:NWChemTceStanza.twoElectronMethod`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:980``
* ``cpmdc:NWChemTceStanza.diskBackend`` -- ``Int32``, default ``-1``; ``schema/Potentials.capnp:981``
* ``cpmdc:NWChemTceStanza.tileSize`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:982``
* ``cpmdc:NWChemTceStanza.cudaDevices`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:983``
* ``cpmdc:NWChemTceStanza.mrcc`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:984``
* ``cpmdc:NWChemTceStanza.tccSpaces`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:985``
* ``cpmdc:NWChemTceStanza.eaCcsd`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:986``
* ``cpmdc:NWChemTceStanza.ipCcsd`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:987``
* ``cpmdc:NWChemTceStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:988``
* ``cpmdc:NWChemTceStanza.freezeMode`` -- ``NWChemTceFreezeMode``, default ``unspecified``; ``schema/Potentials.capnp:989``
* ``cpmdc:NWChemTceStanza.dipole`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:990``
* ``cpmdc:NWChemTceStanza.printLevel`` -- ``NWChemPrintLevel``, default ``unspecified``; ``schema/Potentials.capnp:991``
* ``cpmdc:NWChemTceStanza.printItems`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:992``
* ``cpmdc:NWChemTceStanza.quadrupole`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:993``
* ``cpmdc:NWChemTceStanza.octupole`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:994``
* ``cpmdc:NWChemMrccDataStanza.root`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1000``
* ``cpmdc:NWChemMrccDataStanza.casElectrons`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1001``
* ``cpmdc:NWChemMrccDataStanza.casOrbitals`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1002``
* ``cpmdc:NWChemMrccDataStanza.nref`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1003``
* ``cpmdc:NWChemMrccDataStanza.references`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1004``
* ``cpmdc:NWChemMrccDataStanza.se4t`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1005``
* ``cpmdc:NWChemMrccDataStanza.noAposteriori`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1006``
* ``cpmdc:NWChemMrccDataStanza.subgroupSize`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1007``
* ``cpmdc:NWChemMrccDataStanza.improveTiling`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1008``
* ``cpmdc:NWChemMrccDataStanza.usspt`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1009``
* ``cpmdc:NWChemMrccDataStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1010``
* ``cpmdc:NWChemTaskStanza.theory`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:1018``
* ``cpmdc:NWChemTaskStanza.operation`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:1019``
* ``cpmdc:NWChemTaskStanza.ignore`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1020``
* ``cpmdc:NWChemDriverStanza.maxiter`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1026``
* ``cpmdc:NWChemDriverStanza.tight`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1027``
* ``cpmdc:NWChemDriverStanza.loose`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1028``
* ``cpmdc:NWChemDriverStanza.xyz`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:1029``
* ``cpmdc:NWChemDriverStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1030``
* ``cpmdc:NWChemDriverStanza.gmaxTol`` -- ``Float64``, default ``0``; ``schema/Potentials.capnp:1031``
* ``cpmdc:NWChemDriverStanza.grmsTol`` -- ``Float64``, default ``0``; ``schema/Potentials.capnp:1032``
* ``cpmdc:NWChemDriverStanza.xmaxTol`` -- ``Float64``, default ``0``; ``schema/Potentials.capnp:1033``
* ``cpmdc:NWChemDriverStanza.xrmsTol`` -- ``Float64``, default ``0``; ``schema/Potentials.capnp:1034``
* ``cpmdc:NWChemPropertyStanza.dipole`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1041``
* ``cpmdc:NWChemPropertyStanza.mulliken`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1042``
* ``cpmdc:NWChemPropertyStanza.quadrupol`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1043``
* ``cpmdc:NWChemPropertyStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1044``
* ``cpmdc:NWChemPropertyStanza.octupole`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1045``
* ``cpmdc:NWChemPropertyStanza.esp`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1046``
* ``cpmdc:NWChemPropertyStanza.efield`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1047``
* ``cpmdc:NWChemPropertyStanza.efieldGrad`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1048``
* ``cpmdc:NWChemPropertyStanza.electronDensity`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1049``
* ``cpmdc:NWChemPropertyStanza.spinDensity`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1050``
* ``cpmdc:NWChemPropertyStanza.spinPopulation`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1051``
* ``cpmdc:NWChemPropertyStanza.shielding`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1052``
* ``cpmdc:NWChemPropertyStanza.hyperfine`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1053``
* ``cpmdc:NWChemPropertyStanza.polarizability`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1054``
* ``cpmdc:NWChemMp2Stanza.freezeCore`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1060``
* ``cpmdc:NWChemMp2Stanza.freezeVirtual`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1061``
* ``cpmdc:NWChemMp2Stanza.tight`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1062``
* ``cpmdc:NWChemMp2Stanza.aotol2e`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1063``
* ``cpmdc:NWChemMp2Stanza.aotol2eFock`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1064``
* ``cpmdc:NWChemMp2Stanza.backtol`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1065``
* ``cpmdc:NWChemMp2Stanza.sameSpinScale`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1066``
* ``cpmdc:NWChemMp2Stanza.oppositeSpinScale`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1067``
* ``cpmdc:NWChemMp2Stanza.scs`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:1068``
* ``cpmdc:NWChemMp2Stanza.scratchDisk`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1069``
* ``cpmdc:NWChemMp2Stanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1070``
* ``cpmdc:NWChemTddftStanza.nroots`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1076``
* ``cpmdc:NWChemTddftStanza.tda`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:1077``
* ``cpmdc:NWChemTddftStanza.maxiter`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1078``
* ``cpmdc:NWChemTddftStanza.thresh`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1079``
* ``cpmdc:NWChemTddftStanza.maxvecs`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1080``
* ``cpmdc:NWChemTddftStanza.singlet`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:1081``
* ``cpmdc:NWChemTddftStanza.triplet`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:1082``
* ``cpmdc:NWChemTddftStanza.target`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1083``
* ``cpmdc:NWChemTddftStanza.targetSym`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:1084``
* ``cpmdc:NWChemTddftStanza.symmetry`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:1085``
* ``cpmdc:NWChemTddftStanza.algorithm`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1086``
* ``cpmdc:NWChemTddftStanza.energyCutoff`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1087``
* ``cpmdc:NWChemTddftStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1088``
* ``cpmdc:NWChemTddftStanza.cdspectrum`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1090``
* ``cpmdc:NWChemTddftStanza.giao`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1091``
* ``cpmdc:NWChemTddftStanza.velocity`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1092``
* ``cpmdc:NWChemTddftStanza.civecs`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1093``
* ``cpmdc:NWChemTddftStanza.transden`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1094``
* ``cpmdc:NWChemTddftStanza.ewinLow`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1095``
* ``cpmdc:NWChemTddftStanza.ewinHigh`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1096``
* ``cpmdc:NWChemTddftStanza.gradRoots`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1097``
* ``cpmdc:NWChemBasisStanza.spherical`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1105``
* ``cpmdc:NWChemBasisStanza.segment`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:1106``
* ``cpmdc:NWChemBasisStanza.ecp`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:1107``
* ``cpmdc:NWChemBasisStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1108``
* ``cpmdc:NWChemBasisStanza.libraryRoot`` -- ``NWChemBasisLibraryRoot``, default ``unspecified``; ``schema/Potentials.capnp:1109``
* ``cpmdc:NWChemBasisStanza.angularKind`` -- ``NWChemBasisAngularKind``, default ``unspecified``; ``schema/Potentials.capnp:1110``
* ``cpmdc:NWChemBasisStanza.segmentMode`` -- ``NWChemBasisSegmentMode``, default ``unspecified``; ``schema/Potentials.capnp:1111``
* ``cpmdc:NWChemGeometryStanza.units`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:1118``
* ``cpmdc:NWChemGeometryStanza.symmetry`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:1119``
* ``cpmdc:NWChemGeometryStanza.noautosym`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1120``
* ``cpmdc:NWChemGeometryStanza.noautoz`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1121``
* ``cpmdc:NWChemGeometryStanza.center`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1122``
* ``cpmdc:NWChemGeometryStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1123``
* ``cpmdc:NWChemInputStanza.kind`` -- ``Kind``, default ``generic``; ``schema/Potentials.capnp:1127``
* ``cpmdc:NWChemInputStanza.generic`` -- ``NWChemGenericStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1128``
* ``cpmdc:NWChemInputStanza.dft`` -- ``NWChemDftStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1129``
* ``cpmdc:NWChemInputStanza.set`` -- ``NWChemSetDirective``, default ``(no source default)``; ``schema/Potentials.capnp:1130``
* ``cpmdc:NWChemInputStanza.raw`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1131``
* ``cpmdc:NWChemInputStanza.module`` -- ``NWChemModuleStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1132``
* ``cpmdc:NWChemInputStanza.pseudopotential`` -- ``NWChemPseudopotentialStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1133``
* ``cpmdc:NWChemInputStanza.scf`` -- ``NWChemScfStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1134``
* ``cpmdc:NWChemInputStanza.taskStanza`` -- ``NWChemTaskStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1135``
* ``cpmdc:NWChemInputStanza.driver`` -- ``NWChemDriverStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1136``
* ``cpmdc:NWChemInputStanza.property`` -- ``NWChemPropertyStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1137``
* ``cpmdc:NWChemInputStanza.basisStanza`` -- ``NWChemBasisStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1138``
* ``cpmdc:NWChemInputStanza.geometry`` -- ``NWChemGeometryStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1139``
* ``cpmdc:NWChemInputStanza.nwpw`` -- ``NWChemNwpwStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1140``
* ``cpmdc:NWChemInputStanza.ccsd`` -- ``NWChemCcsdStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1141``
* ``cpmdc:NWChemInputStanza.tce`` -- ``NWChemTceStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1142``
* ``cpmdc:NWChemInputStanza.mrccData`` -- ``NWChemMrccDataStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1143``
* ``cpmdc:NWChemInputStanza.brillouinZone`` -- ``NWChemBrillouinZoneStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1144``
* ``cpmdc:NWChemInputStanza.simulationCell`` -- ``NWChemSimulationCellStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1145``
* ``cpmdc:NWChemInputStanza.mp2`` -- ``NWChemMp2Stanza``, default ``(no source default)``; ``schema/Potentials.capnp:1146``
* ``cpmdc:NWChemInputStanza.tddft`` -- ``NWChemTddftStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1147``
* ``cpmdc:NWChemInputStanza.relativistic`` -- ``NWChemRelativisticStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1148``
* ``cpmdc:NWChemInputStanza.cosmo`` -- ``NWChemCosmoStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1149``
* ``cpmdc:NWChemInputStanza.smd`` -- ``NWChemSmdStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1150``
* ``cpmdc:NWChemInputStanza.constraints`` -- ``NWChemConstraintsStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1151``
* ``cpmdc:NWChemInputStanza.vib`` -- ``NWChemVibStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1152``
* ``cpmdc:NWChemInputStanza.bq`` -- ``NWChemBqStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1153``
* ``cpmdc:NWChemInputStanza.dplot`` -- ``NWChemDplotStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1154``
* ``cpmdc:NWChemInputStanza.esp`` -- ``NWChemEspStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1155``
* ``cpmdc:NWChemInputStanza.qmd`` -- ``NWChemQmdStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1156``
* ``cpmdc:NWChemInputStanza.raman`` -- ``NWChemRamanStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1157``
* ``cpmdc:NWChemInputStanza.fon`` -- ``NWChemFonStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1158``
* ``cpmdc:NWChemInputStanza.neb`` -- ``NWChemNebStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1159``
* ``cpmdc:NWChemInputStanza.stringMethod`` -- ``NWChemStringStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1160``
* ``cpmdc:NWChemInputStanza.gw`` -- ``NWChemGwStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1161``
* ``cpmdc:NWChemInputStanza.etrans`` -- ``NWChemEtransStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1162``
* ``cpmdc:NWChemInputStanza.rism`` -- ``NWChemRismStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1163``
* ``cpmdc:NWChemInputStanza.dimQm`` -- ``NWChemDimQmStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1164``
* ``cpmdc:NWChemInputStanza.metadynamics`` -- ``NWChemMetadynamicsStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1165``
* ``cpmdc:NWChemInputStanza.cellOptimize`` -- ``NWChemCellOptimizeStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1166``
* ``cpmdc:NWChemInputStanza.mepgs`` -- ``NWChemMepgsStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1167``
* ``cpmdc:NWChemInputStanza.tropt`` -- ``NWChemTroptStanza``, default ``(no source default)``; ``schema/Potentials.capnp:1168``
* ``cpmdc:NWChemParams.basis`` -- ``Text``, default ``"sto-3g"``; ``schema/Potentials.capnp:1216``
* ``cpmdc:NWChemParams.theory`` -- ``Text``, default ``"scf"``; ``schema/Potentials.capnp:1217``
* ``cpmdc:NWChemParams.scfType`` -- ``Text``, default ``"rhf"``; ``schema/Potentials.capnp:1218``
* ``cpmdc:NWChemParams.charge`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1219``
* ``cpmdc:NWChemParams.multiplicity`` -- ``Int32``, default ``1``; ``schema/Potentials.capnp:1220``
* ``cpmdc:NWChemParams.enginePath`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:1221``
* ``cpmdc:NWChemParams.nwchemRoot`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:1222``
* ``cpmdc:NWChemParams.task`` -- ``Text``, default ``"gradient"``; ``schema/Potentials.capnp:1223``
* ``cpmdc:NWChemParams.title`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:1224``
* ``cpmdc:NWChemParams.memoryMb`` -- ``UInt32``, default ``0``; ``schema/Potentials.capnp:1225``
* ``cpmdc:NWChemParams.scratchDir`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:1226``
* ``cpmdc:NWChemParams.permanentDir`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:1227``
* ``cpmdc:NWChemParams.inputBlocks`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1228``
* ``cpmdc:NWChemParams.inputStanzas`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1229``
* ``cpmdc:CPMDDirective.keyword`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1242``
* ``cpmdc:CPMDDirective.args`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1243``
* ``cpmdc:CPMDGenericSection.name`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1247``
* ``cpmdc:CPMDGenericSection.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1248``
* ``cpmdc:CPMDSetDirective.key`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1252``
* ``cpmdc:CPMDSetDirective.value`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1253``
* ``cpmdc:CPMDKPoint.coordinates`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1257``
* ``cpmdc:CPMDKPoint.weight`` -- ``Float64``, default ``1.0``; ``schema/Potentials.capnp:1258``
* ``cpmdc:CPMDKPointBand.points`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1262``
* ``cpmdc:CPMDKPointBand.start`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1263``
* ``cpmdc:CPMDKPointBand.end`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1264``
* ``cpmdc:CPMDCouplingSurface.stateI`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1268``
* ``cpmdc:CPMDCouplingSurface.stateJ`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1269``
* ``cpmdc:CPMDCouplingSurface.coefficient`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1270``
* ``cpmdc:CPMDSystemSection.symmetry`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1274``
* ``cpmdc:CPMDSystemSection.angstrom`` -- ``Bool``, default ``true``; ``schema/Potentials.capnp:1275``
* ``cpmdc:CPMDSystemSection.cell`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1276``
* ``cpmdc:CPMDSystemSection.cutOffRy`` -- ``Float64``, default ``70.0``; ``schema/Potentials.capnp:1277``
* ``cpmdc:CPMDSystemSection.scale`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1278``
* ``cpmdc:CPMDSystemSection.charge`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1279``
* ``cpmdc:CPMDSystemSection.multiplicity`` -- ``Int32``, default ``1``; ``schema/Potentials.capnp:1280``
* ``cpmdc:CPMDSystemSection.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1281``
* ``cpmdc:CPMDSystemSection.densityCutOffRy`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1282``
* ``cpmdc:CPMDSystemSection.poissonSolver`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1283``
* ``cpmdc:CPMDSystemSection.poissonParameter`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1284``
* ``cpmdc:CPMDSystemSection.surface`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1285``
* ``cpmdc:CPMDSystemSection.referenceCell`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1286``
* ``cpmdc:CPMDSystemSection.classicalCell`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1287``
* ``cpmdc:CPMDSystemSection.isotropicCell`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1288``
* ``cpmdc:CPMDSystemSection.zFlexibleCell`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1289``
* ``cpmdc:CPMDSystemSection.densityCutoffNumber`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1290``
* ``cpmdc:CPMDSystemSection.dual`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1291``
* ``cpmdc:CPMDSystemSection.constantCutoff`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1292``
* ``cpmdc:CPMDSystemSection.mesh`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1293``
* ``cpmdc:CPMDSystemSection.scaleCartesian`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1294``
* ``cpmdc:CPMDSystemSection.doubleGrid`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1295``
* ``cpmdc:CPMDSystemSection.symmetrizeCoordinates`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1296``
* ``cpmdc:CPMDSystemSection.tesr`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1297``
* ``cpmdc:CPMDSystemSection.polymer`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1298``
* ``cpmdc:CPMDSystemSection.cluster`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1299``
* ``cpmdc:CPMDSystemSection.cutoffShape`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1300``
* ``cpmdc:CPMDSystemSection.hfxCutoff`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1301``
* ``cpmdc:CPMDSystemSection.boxWalls`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1302``
* ``cpmdc:CPMDSystemSection.nSup`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1303``
* ``cpmdc:CPMDSystemSection.states`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1304``
* ``cpmdc:CPMDSystemSection.occupation`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1305``
* ``cpmdc:CPMDSystemSection.occupationFixed`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1306``
* ``cpmdc:CPMDSystemSection.externalField`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1307``
* ``cpmdc:CPMDSystemSection.pressure`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1308``
* ``cpmdc:CPMDSystemSection.stressTensor`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1309``
* ``cpmdc:CPMDSystemSection.shockVelocity`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1310``
* ``cpmdc:CPMDSystemSection.checkSymmetryPrecision`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1311``
* ``cpmdc:CPMDSystemSection.checkSymmetryOff`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1312``
* ``cpmdc:CPMDSystemSection.wCut`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1313``
* ``cpmdc:CPMDSystemSection.wGauss`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1314``
* ``cpmdc:CPMDSystemSection.lowSpinExcitation`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1315``
* ``cpmdc:CPMDSystemSection.lowSpinExcitationLsets`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1316``
* ``cpmdc:CPMDSystemSection.lseParameters`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1317``
* ``cpmdc:CPMDSystemSection.modifiedGoedecker`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1318``
* ``cpmdc:CPMDSystemSection.modifiedGoedeckerParameters`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1319``
* ``cpmdc:CPMDSystemSection.energyProfile`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1320``
* ``cpmdc:CPMDSystemSection.pointGroup`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1321``
* ``cpmdc:CPMDSystemSection.pointGroupDelta`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1322``
* ``cpmdc:CPMDSystemSection.pointGroupMolecule`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1323``
* ``cpmdc:CPMDSystemSection.scaleX`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1324``
* ``cpmdc:CPMDSystemSection.scaleY`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1325``
* ``cpmdc:CPMDSystemSection.scaleZ`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1326``
* ``cpmdc:CPMDSystemSection.kpoints`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1327``
* ``cpmdc:CPMDSystemSection.kpointsScaled`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1328``
* ``cpmdc:CPMDSystemSection.kpointsOnlyDiagonal`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1329``
* ``cpmdc:CPMDSystemSection.kpointsMonkhorstPack`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1330``
* ``cpmdc:CPMDSystemSection.kpointsMonkhorstSymmetrized`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1331``
* ``cpmdc:CPMDSystemSection.kpointsMonkhorstFull`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1332``
* ``cpmdc:CPMDSystemSection.kpointsMonkhorstKdp`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1333``
* ``cpmdc:CPMDSystemSection.kpointsMonkhorstShift`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1334``
* ``cpmdc:CPMDSystemSection.kpointBands`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1335``
* ``cpmdc:CPMDSystemSection.kpointsBlock`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1336``
* ``cpmdc:CPMDSystemSection.kpointsBlockAll`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1337``
* ``cpmdc:CPMDSystemSection.kpointsBlockCalculated`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1338``
* ``cpmdc:CPMDSystemSection.kpointsBlockNoSwap`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1339``
* ``cpmdc:CPMDSystemSection.lowSpinExcitationPenalty`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1340``
* ``cpmdc:CPMDSystemSection.cdftDonorAtoms`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1341``
* ``cpmdc:CPMDSystemSection.cdftDonorWeights`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1342``
* ``cpmdc:CPMDSystemSection.cdftAcceptorAtoms`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1343``
* ``cpmdc:CPMDSystemSection.cdftAcceptorHdasDonors`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1344``
* ``cpmdc:CPMDSystemSection.cdftAcceptorWeights`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1345``
* ``cpmdc:CPMDSystemSection.couplingsFiniteDifference`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1346``
* ``cpmdc:CPMDSystemSection.couplingsFiniteDifferenceDisplacement`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1347``
* ``cpmdc:CPMDSystemSection.couplingsProductDisplacement`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1348``
* ``cpmdc:CPMDSystemSection.couplingsLinres`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1349``
* ``cpmdc:CPMDSystemSection.couplingsLinresTolerance`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1350``
* ``cpmdc:CPMDSystemSection.couplingsLinresNvects`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1351``
* ``cpmdc:CPMDSystemSection.couplingsLinresSpecify`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1352``
* ``cpmdc:CPMDSystemSection.couplingsLinresBruteForce`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1353``
* ``cpmdc:CPMDSystemSection.couplingsLinresThresholds`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1354``
* ``cpmdc:CPMDSystemSection.couplingsSurfaces`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1355``
* ``cpmdc:CPMDSystemSection.couplingsFiniteDifferenceAtoms`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1356``
* ``cpmdc:CPMDSystemSection.cellAbsolute`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1357``
* ``cpmdc:CPMDSystemSection.cellDegree`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1358``
* ``cpmdc:CPMDSystemSection.referenceCellAbsolute`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1359``
* ``cpmdc:CPMDSystemSection.referenceCellDegree`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1360``
* ``cpmdc:CPMDSystemSection.classicalCellAbsolute`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1361``
* ``cpmdc:CPMDSystemSection.classicalCellDegree`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1362``
* ``cpmdc:CPMDSystemSection.cellVectors`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1363``
* ``cpmdc:CPMDSystemSection.referenceCellVectors`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1364``
* ``cpmdc:CPMDCpmdSection.optimizeWavefunction`` -- ``Bool``, default ``true``; ``schema/Potentials.capnp:1368``
* ``cpmdc:CPMDCpmdSection.molecularDynamics`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1369``
* ``cpmdc:CPMDCpmdSection.convergenceOrbitals`` -- ``Float64``, default ``1.0e-6``; ``schema/Potentials.capnp:1370``
* ``cpmdc:CPMDCpmdSection.maxStep`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1371``
* ``cpmdc:CPMDCpmdSection.timestep`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1372``
* ``cpmdc:CPMDCpmdSection.restartWavefunction`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1373``
* ``cpmdc:CPMDCpmdSection.trajectory`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1374``
* ``cpmdc:CPMDCpmdSection.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1375``
* ``cpmdc:CPMDCpmdSection.optimizeGeometry`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1376``
* ``cpmdc:CPMDCpmdSection.maxIter`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1377``
* ``cpmdc:CPMDCpmdSection.convergenceGeometry`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1378``
* ``cpmdc:CPMDCpmdSection.electronMass`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1379``
* ``cpmdc:CPMDCpmdSection.molecularDynamicsCp`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1380``
* ``cpmdc:CPMDCpmdSection.molecularDynamicsBo`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1381``
* ``cpmdc:CPMDCpmdSection.molecularDynamicsEh`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1382``
* ``cpmdc:CPMDCpmdSection.molecularDynamicsPt`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1383``
* ``cpmdc:CPMDCpmdSection.molecularDynamicsClassical`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1384``
* ``cpmdc:CPMDCpmdSection.molecularDynamicsFile`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1385``
* ``cpmdc:CPMDCpmdSection.nose`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1386``
* ``cpmdc:CPMDCpmdSection.noseIons`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1387``
* ``cpmdc:CPMDCpmdSection.noseElectrons`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1388``
* ``cpmdc:CPMDCpmdSection.berendsen`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1389``
* ``cpmdc:CPMDCpmdSection.langevin`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1390``
* ``cpmdc:CPMDCpmdSection.annealing`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1391``
* ``cpmdc:CPMDCpmdSection.quench`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1392``
* ``cpmdc:CPMDCpmdSection.rattle`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1393``
* ``cpmdc:CPMDCpmdSection.shake`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1394``
* ``cpmdc:CPMDCpmdSection.constraint`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1395``
* ``cpmdc:CPMDCpmdSection.trotter`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1396``
* ``cpmdc:CPMDCpmdSection.restart`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1397``
* ``cpmdc:CPMDCpmdSection.printOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1398``
* ``cpmdc:CPMDCpmdSection.storeOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1399``
* ``cpmdc:CPMDCpmdSection.centerMoleculeOff`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1400``
* ``cpmdc:CPMDCpmdSection.centerMoleculeOn`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1401``
* ``cpmdc:CPMDCpmdSection.diis`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1402``
* ``cpmdc:CPMDCpmdSection.odiis`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1403``
* ``cpmdc:CPMDCpmdSection.pcg`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1404``
* ``cpmdc:CPMDCpmdSection.diagonalization`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1405``
* ``cpmdc:CPMDCpmdSection.freeEnergy`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1406``
* ``cpmdc:CPMDCpmdSection.interface`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1407``
* ``cpmdc:CPMDCpmdSection.qmmm`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1408``
* ``cpmdc:CPMDCpmdSection.bicanonicalEnsemble`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1409``
* ``cpmdc:CPMDCpmdSection.cdft`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1410``
* ``cpmdc:CPMDCpmdSection.properties`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1411``
* ``cpmdc:CPMDCpmdSection.vdwCorrection`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1412``
* ``cpmdc:CPMDCpmdSection.vdwWannier`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1413``
* ``cpmdc:CPMDCpmdSection.dcacp`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1414``
* ``cpmdc:CPMDCpmdSection.isolatedMolecule`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1415``
* ``cpmdc:CPMDCpmdSection.maxRuntime`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1416``
* ``cpmdc:CPMDCpmdSection.timestepElectrons`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1417``
* ``cpmdc:CPMDCpmdSection.timestepIons`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1418``
* ``cpmdc:CPMDCpmdSection.cellMass`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1419``
* ``cpmdc:CPMDCpmdSection.temperatureElectron`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1420``
* ``cpmdc:CPMDCpmdSection.temperature`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1421``
* ``cpmdc:CPMDCpmdSection.temperatureRamp`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1422``
* ``cpmdc:CPMDCpmdSection.temperatureRampTime`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1423``
* ``cpmdc:CPMDCpmdSection.temperatureRampRate`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1424``
* ``cpmdc:CPMDCpmdSection.rescaleOldVelocities`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1425``
* ``cpmdc:CPMDCpmdSection.reverseVelocities`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1426``
* ``cpmdc:CPMDCpmdSection.subtractComVelocity`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1427``
* ``cpmdc:CPMDCpmdSection.subtractRotVelocity`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1428``
* ``cpmdc:CPMDCpmdSection.prngSeed`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1429``
* ``cpmdc:CPMDCpmdSection.tempControlIons`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1430``
* ``cpmdc:CPMDCpmdSection.tempControlElectrons`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1431``
* ``cpmdc:CPMDCpmdSection.tempControlCell`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1432``
* ``cpmdc:CPMDCpmdSection.berendsenIons`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1433``
* ``cpmdc:CPMDCpmdSection.berendsenElectrons`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1434``
* ``cpmdc:CPMDCpmdSection.berendsenCell`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1435``
* ``cpmdc:CPMDCpmdSection.noseIonsThermostat`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1436``
* ``cpmdc:CPMDCpmdSection.noseElectronsThermostat`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1437``
* ``cpmdc:CPMDCpmdSection.noseCellThermostat`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1438``
* ``cpmdc:CPMDCpmdSection.noseParameters`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1439``
* ``cpmdc:CPMDCpmdSection.convergenceCell`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1440``
* ``cpmdc:CPMDCpmdSection.convergenceAdapt`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1441``
* ``cpmdc:CPMDCpmdSection.convergenceEnergy`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1442``
* ``cpmdc:CPMDCpmdSection.convergenceCalfor`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1443``
* ``cpmdc:CPMDCpmdSection.convergenceRelax`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1444``
* ``cpmdc:CPMDCpmdSection.convergenceRhofix`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1445``
* ``cpmdc:CPMDCpmdSection.convergenceInitial`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1446``
* ``cpmdc:CPMDCpmdSection.convergenceConstraint`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1447``
* ``cpmdc:CPMDCpmdSection.annealingIons`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1448``
* ``cpmdc:CPMDCpmdSection.annealingElectrons`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1449``
* ``cpmdc:CPMDCpmdSection.annealingCell`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1450``
* ``cpmdc:CPMDCpmdSection.dampingIons`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1451``
* ``cpmdc:CPMDCpmdSection.dampingElectrons`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1452``
* ``cpmdc:CPMDCpmdSection.dampingCell`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1453``
* ``cpmdc:CPMDCpmdSection.hessian`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1454``
* ``cpmdc:CPMDCpmdSection.project`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1455``
* ``cpmdc:CPMDCpmdSection.stressTensorSample`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1456``
* ``cpmdc:CPMDCpmdSection.stressTensorVirial`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1457``
* ``cpmdc:CPMDCpmdSection.classStressSample`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1458``
* ``cpmdc:CPMDCpmdSection.storeSelection`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1459``
* ``cpmdc:CPMDCpmdSection.storeInterval`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1460``
* ``cpmdc:CPMDCpmdSection.storeSelfConsistentInterval`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1461``
* ``cpmdc:CPMDCpmdSection.storeOffSelection`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1462``
* ``cpmdc:CPMDCpmdSection.restFileCount`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1463``
* ``cpmdc:CPMDCpmdSection.restFileSample`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1464``
* ``cpmdc:CPMDCpmdSection.trajectoryOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1465``
* ``cpmdc:CPMDCpmdSection.trajectorySample`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1466``
* ``cpmdc:CPMDCpmdSection.trajectoryRange`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1467``
* ``cpmdc:CPMDCpmdSection.movieSample`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1468``
* ``cpmdc:CPMDCpmdSection.movieOff`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1469``
* ``cpmdc:CPMDCpmdSection.energyBands`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1470``
* ``cpmdc:CPMDCpmdSection.externalPotential`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1471``
* ``cpmdc:CPMDCpmdSection.externalPotentialAdd`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1472``
* ``cpmdc:CPMDCpmdSection.electrostaticPotential`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1473``
* ``cpmdc:CPMDCpmdSection.electrostaticPotentialSample`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1474``
* ``cpmdc:CPMDCpmdSection.dipoleDynamicsSample`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1475``
* ``cpmdc:CPMDCpmdSection.dipoleDynamicsWannier`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1476``
* ``cpmdc:CPMDCpmdSection.rhoOut`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1477``
* ``cpmdc:CPMDCpmdSection.rhoOutSample`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1478``
* ``cpmdc:CPMDCpmdSection.rhoOutBandsCount`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1479``
* ``cpmdc:CPMDCpmdSection.rhoOutBands`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1480``
* ``cpmdc:CPMDCpmdSection.elf`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1481``
* ``cpmdc:CPMDCpmdSection.elfParameters`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1482``
* ``cpmdc:CPMDCpmdSection.wannierParameters`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1483``
* ``cpmdc:CPMDCpmdSection.wannierOptimization`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1484``
* ``cpmdc:CPMDCpmdSection.wannierType`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1485``
* ``cpmdc:CPMDCpmdSection.wannierReference`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1486``
* ``cpmdc:CPMDCpmdSection.wannierSerial`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1487``
* ``cpmdc:CPMDCpmdSection.wannierDos`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1488``
* ``cpmdc:CPMDCpmdSection.wannierMolecular`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1489``
* ``cpmdc:CPMDCpmdSection.wannierWfnOutOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1490``
* ``cpmdc:CPMDCpmdSection.wannierWfnOutPayload`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1491``
* ``cpmdc:CPMDCpmdSection.compress`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1492``
* ``cpmdc:CPMDCpmdSection.memory`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1493``
* ``cpmdc:CPMDCpmdSection.realSpaceWfnKeep`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1494``
* ``cpmdc:CPMDCpmdSection.realSpaceWfnSize`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1495``
* ``cpmdc:CPMDCpmdSection.splineOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1496``
* ``cpmdc:CPMDCpmdSection.splinePoints`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1497``
* ``cpmdc:CPMDCpmdSection.splineRange`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1498``
* ``cpmdc:CPMDCpmdSection.finiteDifferences`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1499``
* ``cpmdc:CPMDCpmdSection.taskGroups`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1500``
* ``cpmdc:CPMDCpmdSection.taskGroupsCount`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1501``
* ``cpmdc:CPMDCpmdSection.distributeFnl`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1502``
* ``cpmdc:CPMDCpmdSection.filePath`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1503``
* ``cpmdc:CPMDCpmdSection.benchmark`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1504``
* ``cpmdc:CPMDCpmdSection.mirror`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1505``
* ``cpmdc:CPMDCpmdSection.shiftPotential`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1506``
* ``cpmdc:CPMDCpmdSection.glocalizationParameters`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1507``
* ``cpmdc:CPMDCpmdSection.glocalizationOptimization`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1508``
* ``cpmdc:CPMDCpmdSection.gfunctionalType`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1509``
* ``cpmdc:CPMDCpmdSection.spreadRspace`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1510``
* ``cpmdc:CPMDCpmdSection.gUnitarityOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1511``
* ``cpmdc:CPMDCpmdSection.stepTuning`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1512``
* ``cpmdc:CPMDCpmdSection.gAntisym`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1513``
* ``cpmdc:CPMDCpmdSection.gAntisymPenalty`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1514``
* ``cpmdc:CPMDCpmdSection.gKick`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1515``
* ``cpmdc:CPMDCpmdSection.gComplex`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1516``
* ``cpmdc:CPMDCpmdSection.gReal`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1517``
* ``cpmdc:CPMDCpmdSection.readMatrix`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1518``
* ``cpmdc:CPMDCpmdSection.gStepTune`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1519``
* ``cpmdc:CPMDCpmdSection.glocWfnOutOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1520``
* ``cpmdc:CPMDCpmdSection.glocWfnOutPayload`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1521``
* ``cpmdc:CPMDCpmdSection.noGeoCheck`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1522``
* ``cpmdc:CPMDCpmdSection.brokenSymmetry`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1523``
* ``cpmdc:CPMDCpmdSection.distributedLinalg`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1524``
* ``cpmdc:CPMDCpmdSection.linalgNewOrtho`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1525``
* ``cpmdc:CPMDCpmdSection.disorthoBlockSize`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1526``
* ``cpmdc:CPMDCpmdSection.statesBlockSize`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1527``
* ``cpmdc:CPMDCpmdSection.allToAllPrecision`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1528``
* ``cpmdc:CPMDCpmdSection.gshell`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1529``
* ``cpmdc:CPMDCpmdSection.localPotential`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1530``
* ``cpmdc:CPMDCpmdSection.cdftOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1531``
* ``cpmdc:CPMDCpmdSection.cdftPayload`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1532``
* ``cpmdc:CPMDCpmdSection.cdftHdaPayload`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1533``
* ``cpmdc:CPMDCpmdSection.vgfactor`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1534``
* ``cpmdc:CPMDCpmdSection.vMirror`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1535``
* ``cpmdc:CPMDCpmdSection.combineSystemsOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1536``
* ``cpmdc:CPMDCpmdSection.combineSystemsPayload`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1537``
* ``cpmdc:CPMDCpmdSection.combineSystemsSabPayload`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1538``
* ``cpmdc:CPMDCpmdSection.kshamOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1539``
* ``cpmdc:CPMDCpmdSection.kshamPayload`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1540``
* ``cpmdc:CPMDCpmdSection.czonesSet`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1541``
* ``cpmdc:CPMDCpmdSection.woutOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1542``
* ``cpmdc:CPMDCpmdSection.woutPayload`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1543``
* ``cpmdc:CPMDCpmdSection.xfmqcTrajectories`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1544``
* ``cpmdc:CPMDCpmdSection.molecularDynamicsFileOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1545``
* ``cpmdc:CPMDCpmdSection.molecularDynamicsBdTrajectories`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1546``
* ``cpmdc:CPMDCpmdSection.parrinelloRahmanOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1547``
* ``cpmdc:CPMDCpmdSection.optimizeGeometryOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1548``
* ``cpmdc:CPMDCpmdSection.optimizeGeometrySample`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1549``
* ``cpmdc:CPMDCpmdSection.optimizeCombinedOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1550``
* ``cpmdc:CPMDCpmdSection.optimizeCombinedSample`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1551``
* ``cpmdc:CPMDCpmdSection.cheby`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1552``
* ``cpmdc:CPMDCpmdSection.cayley`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1553``
* ``cpmdc:CPMDCpmdSection.rungeKutta`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1554``
* ``cpmdc:CPMDCpmdSection.forceMatch`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1555``
* ``cpmdc:CPMDCpmdSection.debugOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1556``
* ``cpmdc:CPMDCpmdSection.kohnShamEnergiesOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1557``
* ``cpmdc:CPMDCpmdSection.kohnShamEnergiesCount`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1558``
* ``cpmdc:CPMDCpmdSection.surfaceHoppingOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1559``
* ``cpmdc:CPMDCpmdSection.roksOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1560``
* ``cpmdc:CPMDCpmdSection.roksExpertPayload`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1561``
* ``cpmdc:CPMDCpmdSection.pathSampling`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1562``
* ``cpmdc:CPMDCpmdSection.fixrhoUpwfnOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1563``
* ``cpmdc:CPMDCpmdSection.fixrhoVectors`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1564``
* ``cpmdc:CPMDCpmdSection.fixrhoLoop`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1565``
* ``cpmdc:CPMDCpmdSection.fixrhoWftol`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1566``
* ``cpmdc:CPMDCpmdSection.bogoliubovCorrection`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1567``
* ``cpmdc:CPMDCpmdSection.vibrationalAnalysisOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1568``
* ``cpmdc:CPMDCpmdSection.vibrationalAnalysisSample`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1569``
* ``cpmdc:CPMDCpmdSection.vibrationalAnalysisMode`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1570``
* ``cpmdc:CPMDCpmdSection.electronicSpectra`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1571``
* ``cpmdc:CPMDCpmdSection.spinOrbitCouplingStates`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1572``
* ``cpmdc:CPMDCpmdSection.propagationSpectra`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1573``
* ``cpmdc:CPMDCpmdSection.propagationDistrub`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1574``
* ``cpmdc:CPMDCpmdSection.gaugePulse`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1575``
* ``cpmdc:CPMDCpmdSection.gaugeFieldFrequency`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1576``
* ``cpmdc:CPMDCpmdSection.nacv`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1577``
* ``cpmdc:CPMDCpmdSection.orbitalHardnessOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1578``
* ``cpmdc:CPMDCpmdSection.pathIntegral`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1579``
* ``cpmdc:CPMDCpmdSection.pathMinimization`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1580``
* ``cpmdc:CPMDCpmdSection.langevinOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1581``
* ``cpmdc:CPMDCpmdSection.langevinParameter`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1582``
* ``cpmdc:CPMDCpmdSection.qmmmEasy`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1583``
* ``cpmdc:CPMDCpmdSection.interfaceOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1584``
* ``cpmdc:CPMDCpmdSection.trotterFactorCount`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1585``
* ``cpmdc:CPMDCpmdSection.trotterFactorPayload`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1586``
* ``cpmdc:CPMDCpmdSection.linearResponse`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1587``
* ``cpmdc:CPMDCpmdSection.harmonicReference`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1588``
* ``cpmdc:CPMDCpmdSection.scaledMasses`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1589``
* ``cpmdc:CPMDCpmdSection.tddft`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1590``
* ``cpmdc:CPMDCpmdSection.ssic`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1591``
* ``cpmdc:CPMDCpmdSection.nonorthogonalOrbitalsOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1592``
* ``cpmdc:CPMDCpmdSection.nonorthogonalOrbitalsLimit`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1593``
* ``cpmdc:CPMDCpmdSection.lanczosDiagonalizationOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1594``
* ``cpmdc:CPMDCpmdSection.lanczosParametersCount`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1595``
* ``cpmdc:CPMDCpmdSection.lanczosParametersPayload`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1596``
* ``cpmdc:CPMDCpmdSection.davidsonDiagonalization`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1597``
* ``cpmdc:CPMDCpmdSection.davidsonParameters`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1598``
* ``cpmdc:CPMDCpmdSection.alexanderMixing`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1599``
* ``cpmdc:CPMDCpmdSection.andersonMixingGspace`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1600``
* ``cpmdc:CPMDCpmdSection.andersonMixingCount`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1601``
* ``cpmdc:CPMDCpmdSection.andersonMixingPayload`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1602``
* ``cpmdc:CPMDCpmdSection.broydenMixingOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1603``
* ``cpmdc:CPMDCpmdSection.broydenMixingPayload`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1604``
* ``cpmdc:CPMDCpmdSection.diisMixingCount`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1605``
* ``cpmdc:CPMDCpmdSection.diisMixingPayload`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1606``
* ``cpmdc:CPMDCpmdSection.moverhoMixing`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1607``
* ``cpmdc:CPMDCpmdSection.extrapolateWfnOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1608``
* ``cpmdc:CPMDCpmdSection.extrapolateWfnOrder`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1609``
* ``cpmdc:CPMDCpmdSection.extrapolateConstraintOrder`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1610``
* ``cpmdc:CPMDCpmdSection.tsdeOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1611``
* ``cpmdc:CPMDCpmdSection.tsdpOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1612``
* ``cpmdc:CPMDCpmdSection.tcgp`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1613``
* ``cpmdc:CPMDCpmdSection.tsdc`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1614``
* ``cpmdc:CPMDCpmdSection.steepestDescentOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1615``
* ``cpmdc:CPMDCpmdSection.conjugateGradientOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1616``
* ``cpmdc:CPMDCpmdSection.odiisOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1617``
* ``cpmdc:CPMDCpmdSection.odiisVectors`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1618``
* ``cpmdc:CPMDCpmdSection.hamiltonianCutoff`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1619``
* ``cpmdc:CPMDCpmdSection.gdiisVectors`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1620``
* ``cpmdc:CPMDCpmdSection.lbfgsOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1621``
* ``cpmdc:CPMDCpmdSection.lbfgsPayload`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1622``
* ``cpmdc:CPMDCpmdSection.prfoOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1623``
* ``cpmdc:CPMDCpmdSection.prfoPayload`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1624``
* ``cpmdc:CPMDCpmdSection.hesscore`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1625``
* ``cpmdc:CPMDCpmdSection.bfgs`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1626``
* ``cpmdc:CPMDCpmdSection.rfoOrder`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1627``
* ``cpmdc:CPMDCpmdSection.inrParametersCount`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1628``
* ``cpmdc:CPMDCpmdSection.inrParametersPayload`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1629``
* ``cpmdc:CPMDCpmdSection.implicitNewtonOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1630``
* ``cpmdc:CPMDCpmdSection.implicitNewtonMaxIter`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1631``
* ``cpmdc:CPMDCpmdSection.mixsd`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1632``
* ``cpmdc:CPMDCpmdSection.mixdiis`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1633``
* ``cpmdc:CPMDCpmdSection.restartOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1634``
* ``cpmdc:CPMDCpmdSection.intFileOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1635``
* ``cpmdc:CPMDCpmdSection.intFileName`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1636``
* ``cpmdc:CPMDCpmdSection.initializeWavefunctionOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1637``
* ``cpmdc:CPMDCpmdSection.rattleParameters`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1638``
* ``cpmdc:CPMDCpmdSection.orthogonalizationOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1639``
* ``cpmdc:CPMDCpmdSection.quenchOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1640``
* ``cpmdc:CPMDCpmdSection.randomizeOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1641``
* ``cpmdc:CPMDCpmdSection.randomizeAmplitude`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1642``
* ``cpmdc:CPMDCpmdSection.useMts`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1643``
* ``cpmdc:CPMDCpmdSection.nabdyZmax`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1644``
* ``cpmdc:CPMDCpmdSection.nabdySoft`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1645``
* ``cpmdc:CPMDCpmdSection.nabdyRedistributeAmplitude`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1646``
* ``cpmdc:CPMDCpmdSection.nabdyScaleP`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1647``
* ``cpmdc:CPMDCpmdSection.nabdyThermo`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1648``
* ``cpmdc:CPMDCpmdSection.noseIonsOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1649``
* ``cpmdc:CPMDCpmdSection.useInStream`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1650``
* ``cpmdc:CPMDCpmdSection.useOutStream`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1651``
* ``cpmdc:CPMDCpmdSection.useCublas`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1652``
* ``cpmdc:CPMDCpmdSection.useCufft`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1653``
* ``cpmdc:CPMDCpmdSection.blasNStreamsPerDevice`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1654``
* ``cpmdc:CPMDCpmdSection.blasNDevicesPerTask`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1655``
* ``cpmdc:CPMDCpmdSection.fftNStreamsPerDevice`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1656``
* ``cpmdc:CPMDCpmdSection.fftNDevicesPerTask`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1657``
* ``cpmdc:CPMDCpmdSection.useMpiIo`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1658``
* ``cpmdc:CPMDCpmdSection.traceOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1659``
* ``cpmdc:CPMDCpmdSection.traceProcedure`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1660``
* ``cpmdc:CPMDCpmdSection.traceMaxDepth`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1661``
* ``cpmdc:CPMDCpmdSection.traceMaxCalls`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1662``
* ``cpmdc:CPMDCpmdSection.structureOptions`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1663``
* ``cpmdc:CPMDCpmdSection.structureSelection`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1664``
* ``cpmdc:CPMDCpmdSection.wannierNproc`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1665``
* ``cpmdc:CPMDCpmdSection.wannierRelocalizeInScf`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1666``
* ``cpmdc:CPMDCpmdSection.wannierRecomputeDipoleMatricesEvery`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1667``
* ``cpmdc:CPMDCpmdSection.wannierRelocalizeEvery`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1668``
* ``cpmdc:CPMDCpmdSection.paraUseMpiInPlace`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1669``
* ``cpmdc:CPMDCpmdSection.paraBuffSize`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1670``
* ``cpmdc:CPMDCpmdSection.paraStackBuffSize`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1671``
* ``cpmdc:CPMDCpmdSection.cpGroups`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1672``
* ``cpmdc:CPMDCpmdSection.fileFusionPayload`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1673``
* ``cpmdc:CPMDCpmdSection.fileMergePayload`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1674``
* ``cpmdc:CPMDCpmdSection.fileSeparationPayload`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1675``
* ``cpmdc:CPMDCpmdSection.noReset`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1676``
* ``cpmdc:CPMDCpmdSection.lbfgsNtrust`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1677``
* ``cpmdc:CPMDCpmdSection.lbfgsNrestt`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1678``
* ``cpmdc:CPMDCpmdSection.lbfgsNtrstr`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1679``
* ``cpmdc:CPMDCpmdSection.lbfgsTrustr`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1680``
* ``cpmdc:CPMDCpmdSection.prfoMode`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1681``
* ``cpmdc:CPMDCpmdSection.prfoMdlock`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1682``
* ``cpmdc:CPMDCpmdSection.prfoTolenv`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1683``
* ``cpmdc:CPMDCpmdSection.prfoTrustp`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1684``
* ``cpmdc:CPMDCpmdSection.prfoOmin`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1685``
* ``cpmdc:CPMDCpmdSection.prfoNsvib`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1686``
* ``cpmdc:CPMDCpmdSection.prfoCoreAtoms`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1687``
* ``cpmdc:CPMDCpmdSection.prfoNsmaxp`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1688``
* ``cpmdc:CPMDCpmdSection.prfoProjectedHessian`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1689``
* ``cpmdc:CPMDCpmdSection.prfoDisplacement`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1690``
* ``cpmdc:CPMDCpmdSection.prfoHessianType`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1691``
* ``cpmdc:CPMDCpmdSection.lsd`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1692``
* ``cpmdc:CPMDCpmdSection.checkMemory`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1693``
* ``cpmdc:CPMDCpmdSection.trotterFactorizationOff`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1694``
* ``cpmdc:CPMDCpmdSection.damping`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1695``
* ``cpmdc:CPMDCpmdSection.dipoleDynamics`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1696``
* ``cpmdc:CPMDCpmdSection.realSpaceWfn`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1697``
* ``cpmdc:CPMDCpmdSection.noseIonsLocalT0`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1698``
* ``cpmdc:CPMDCpmdSection.noseIonsLocalThermostatCount`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1699``
* ``cpmdc:CPMDCpmdSection.noseIonsLocalThermostats`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1700``
* ``cpmdc:CPMDCpmdSection.noseIonsLocalRangeCount`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1701``
* ``cpmdc:CPMDCpmdSection.noseIonsLocalRanges`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1702``
* ``cpmdc:CPMDCpmdSection.noseIonsCafesGroupCount`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1703``
* ``cpmdc:CPMDCpmdSection.noseIonsCafesGroups`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1704``
* ``cpmdc:CPMDCpmdSection.trotterFactorization`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1705``
* ``cpmdc:CPMDDftSection.functional`` -- ``Text``, default ``"BLYP"``; ``schema/Potentials.capnp:1709``
* ``cpmdc:CPMDDftSection.lsd`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1710``
* ``cpmdc:CPMDDftSection.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1711``
* ``cpmdc:CPMDDftSection.gcCutoff`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1712``
* ``cpmdc:CPMDDftSection.xcDriver`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1713``
* ``cpmdc:CPMDDftSection.libxc`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1714``
* ``cpmdc:CPMDDftSection.lrKernel`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1715``
* ``cpmdc:CPMDDftSection.refunct`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1716``
* ``cpmdc:CPMDDftSection.mtsHighFunc`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1717``
* ``cpmdc:CPMDDftSection.mtsLowFunc`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1718``
* ``cpmdc:CPMDDftSection.hfx`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1719``
* ``cpmdc:CPMDDftSection.hfxScreening`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1720``
* ``cpmdc:CPMDDftSection.hubbard`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1721``
* ``cpmdc:CPMDDftSection.alpha`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1722``
* ``cpmdc:CPMDDftSection.beta`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1723``
* ``cpmdc:CPMDDftSection.oldCode`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1724``
* ``cpmdc:CPMDDftSection.newCode`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1725``
* ``cpmdc:CPMDDftSection.correlation`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1726``
* ``cpmdc:CPMDDftSection.exchange`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1727``
* ``cpmdc:CPMDDftSection.becke88`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1728``
* ``cpmdc:CPMDDftSection.hubbardU`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1729``
* ``cpmdc:CPMDDftSection.hfxWfcCutoff`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1730``
* ``cpmdc:CPMDDftSection.hfxBlock`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1731``
* ``cpmdc:CPMDDftSection.hfxDistribution`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:1732``
* ``cpmdc:CPMDAtomsPseudopotential.element`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1736``
* ``cpmdc:CPMDAtomsPseudopotential.path`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1737``
* ``cpmdc:CPMDAtomsPseudopotential.lmax`` -- ``Int32``, default ``-1``; ``schema/Potentials.capnp:1738``
* ``cpmdc:CPMDAtomsPseudopotential.loc`` -- ``Int32``, default ``-1``; ``schema/Potentials.capnp:1739``
* ``cpmdc:CPMDAtomsPseudopotential.skip`` -- ``Int32``, default ``-1``; ``schema/Potentials.capnp:1740``
* ``cpmdc:CPMDAtomsPseudopotential.kleinmanBylander`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1741``
* ``cpmdc:CPMDAtomsPseudopotential.raggio`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1742``
* ``cpmdc:CPMDAtomsPseudopotential.nonlinearCore`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1743``
* ``cpmdc:CPMDAtomConstraint.kind`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1749``
* ``cpmdc:CPMDAtomConstraint.atoms`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1750``
* ``cpmdc:CPMDAtomConstraint.target`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1751``
* ``cpmdc:CPMDAtomConstraint.growth`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1752``
* ``cpmdc:CPMDIsotope.element`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1756``
* ``cpmdc:CPMDIsotope.mass`` -- ``Float64``, default ``(no source default)``; ``schema/Potentials.capnp:1757``
* ``cpmdc:CPMDAtomVelocity.atom`` -- ``Int32``, default ``(no source default)``; ``schema/Potentials.capnp:1761``
* ``cpmdc:CPMDAtomVelocity.velocity`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1762``
* ``cpmdc:CPMDDummyAtom.type`` -- ``Int32``, default ``1``; ``schema/Potentials.capnp:1766``
* ``cpmdc:CPMDDummyAtom.atoms`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1767``
* ``cpmdc:CPMDDummyAtom.weights`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1768``
* ``cpmdc:CPMDAtomsSection.pseudopotentials`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1772``
* ``cpmdc:CPMDAtomsSection.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1775``
* ``cpmdc:CPMDAtomsSection.constraints`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1776``
* ``cpmdc:CPMDAtomsSection.isotopes`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1777``
* ``cpmdc:CPMDAtomsSection.velocities`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1778``
* ``cpmdc:CPMDAtomsSection.dummyAtoms`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1779``
* ``cpmdc:CPMDAtomsSection.changeBonds`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1780``
* ``cpmdc:CPMDAtomsSection.generate`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1781``
* ``cpmdc:CPMDVdwSection.empiricalCorrection`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1788``
* ``cpmdc:CPMDVdwSection.grimme`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:1789``
* ``cpmdc:CPMDVdwSection.s6`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1790``
* ``cpmdc:CPMDVdwSection.vdwCutoff`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1791``
* ``cpmdc:CPMDVdwSection.vdwCell`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1792``
* ``cpmdc:CPMDVdwSection.radius`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1793``
* ``cpmdc:CPMDVdwSection.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1794``
* ``cpmdc:CPMDHubbardU.element`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1800``
* ``cpmdc:CPMDHubbardU.l`` -- ``Int32``, default ``2``; ``schema/Potentials.capnp:1801``
* ``cpmdc:CPMDHubbardU.u`` -- ``Float64``, default ``(no source default)``; ``schema/Potentials.capnp:1802``
* ``cpmdc:CPMDDirectiveSection.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1806``
* ``cpmdc:CPMDDirectiveSection.subsections`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1807``
* ``cpmdc:CPMDInputSection.generic`` -- ``CPMDGenericSection``, default ``(no source default)``; ``schema/Potentials.capnp:1843``
* ``cpmdc:CPMDInputSection.system`` -- ``CPMDSystemSection``, default ``(no source default)``; ``schema/Potentials.capnp:1844``
* ``cpmdc:CPMDInputSection.cpmd`` -- ``CPMDCpmdSection``, default ``(no source default)``; ``schema/Potentials.capnp:1845``
* ``cpmdc:CPMDInputSection.dft`` -- ``CPMDDftSection``, default ``(no source default)``; ``schema/Potentials.capnp:1846``
* ``cpmdc:CPMDInputSection.atoms`` -- ``CPMDAtomsSection``, default ``(no source default)``; ``schema/Potentials.capnp:1847``
* ``cpmdc:CPMDInputSection.set`` -- ``CPMDSetDirective``, default ``(no source default)``; ``schema/Potentials.capnp:1848``
* ``cpmdc:CPMDInputSection.raw`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1849``
* ``cpmdc:CPMDInputSection.atom`` -- ``CPMDDirectiveSection``, default ``(no source default)``; ``schema/Potentials.capnp:1850``
* ``cpmdc:CPMDInputSection.basis`` -- ``CPMDDirectiveSection``, default ``(no source default)``; ``schema/Potentials.capnp:1851``
* ``cpmdc:CPMDInputSection.clas`` -- ``CPMDDirectiveSection``, default ``(no source default)``; ``schema/Potentials.capnp:1852``
* ``cpmdc:CPMDInputSection.eam`` -- ``CPMDDirectiveSection``, default ``(no source default)``; ``schema/Potentials.capnp:1853``
* ``cpmdc:CPMDInputSection.exte`` -- ``CPMDDirectiveSection``, default ``(no source default)``; ``schema/Potentials.capnp:1854``
* ``cpmdc:CPMDInputSection.hardness`` -- ``CPMDDirectiveSection``, default ``(no source default)``; ``schema/Potentials.capnp:1855``
* ``cpmdc:CPMDInputSection.info`` -- ``CPMDDirectiveSection``, default ``(no source default)``; ``schema/Potentials.capnp:1856``
* ``cpmdc:CPMDInputSection.linres`` -- ``CPMDDirectiveSection``, default ``(no source default)``; ``schema/Potentials.capnp:1857``
* ``cpmdc:CPMDInputSection.molstates`` -- ``CPMDDirectiveSection``, default ``(no source default)``; ``schema/Potentials.capnp:1858``
* ``cpmdc:CPMDInputSection.mts`` -- ``CPMDDirectiveSection``, default ``(no source default)``; ``schema/Potentials.capnp:1859``
* ``cpmdc:CPMDInputSection.nlcc`` -- ``CPMDDirectiveSection``, default ``(no source default)``; ``schema/Potentials.capnp:1860``
* ``cpmdc:CPMDInputSection.path`` -- ``CPMDDirectiveSection``, default ``(no source default)``; ``schema/Potentials.capnp:1861``
* ``cpmdc:CPMDInputSection.pimd`` -- ``CPMDDirectiveSection``, default ``(no source default)``; ``schema/Potentials.capnp:1862``
* ``cpmdc:CPMDInputSection.potential`` -- ``CPMDDirectiveSection``, default ``(no source default)``; ``schema/Potentials.capnp:1863``
* ``cpmdc:CPMDInputSection.prop`` -- ``CPMDDirectiveSection``, default ``(no source default)``; ``schema/Potentials.capnp:1864``
* ``cpmdc:CPMDInputSection.ptddft`` -- ``CPMDDirectiveSection``, default ``(no source default)``; ``schema/Potentials.capnp:1865``
* ``cpmdc:CPMDInputSection.resp`` -- ``CPMDDirectiveSection``, default ``(no source default)``; ``schema/Potentials.capnp:1866``
* ``cpmdc:CPMDInputSection.tddft`` -- ``CPMDDirectiveSection``, default ``(no source default)``; ``schema/Potentials.capnp:1867``
* ``cpmdc:CPMDInputSection.vdw`` -- ``CPMDDirectiveSection``, default ``(no source default)``; ``schema/Potentials.capnp:1868``
* ``cpmdc:CPMDInputSection.vectors`` -- ``CPMDDirectiveSection``, default ``(no source default)``; ``schema/Potentials.capnp:1869``
* ``cpmdc:CPMDInputSection.wavefunction`` -- ``CPMDDirectiveSection``, default ``(no source default)``; ``schema/Potentials.capnp:1870``
* ``cpmdc:CPMDInputSection.vdwParams`` -- ``CPMDVdwSection``, default ``(no source default)``; ``schema/Potentials.capnp:1871``
* ``cpmdc:CPMDInputSection.propParams`` -- ``CPMDPropSection``, default ``(no source default)``; ``schema/Potentials.capnp:1872``
* ``cpmdc:CPMDInputSection.linresParams`` -- ``CPMDLinresSection``, default ``(no source default)``; ``schema/Potentials.capnp:1873``
* ``cpmdc:CPMDInputSection.pimdParams`` -- ``CPMDPimdSection``, default ``(no source default)``; ``schema/Potentials.capnp:1874``
* ``cpmdc:CPMDInputSection.pathParams`` -- ``CPMDPathSection``, default ``(no source default)``; ``schema/Potentials.capnp:1875``
* ``cpmdc:CPMDInputSection.tddftParams`` -- ``CPMDTddftSection``, default ``(no source default)``; ``schema/Potentials.capnp:1876``
* ``cpmdc:CPMDInputSection.respParams`` -- ``CPMDRespSection``, default ``(no source default)``; ``schema/Potentials.capnp:1877``
* ``cpmdc:CPMDInputSection.exteParams`` -- ``CPMDExteSection``, default ``(no source default)``; ``schema/Potentials.capnp:1878``
* ``cpmdc:CPMDInputSection.vectorsParams`` -- ``CPMDVectorsSection``, default ``(no source default)``; ``schema/Potentials.capnp:1879``
* ``cpmdc:CPMDParams.functional`` -- ``Text``, default ``"BLYP"``; ``schema/Potentials.capnp:1889``
* ``cpmdc:CPMDParams.cutOffRy`` -- ``Float64``, default ``70.0``; ``schema/Potentials.capnp:1890``
* ``cpmdc:CPMDParams.charge`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1891``
* ``cpmdc:CPMDParams.multiplicity`` -- ``Int32``, default ``1``; ``schema/Potentials.capnp:1892``
* ``cpmdc:CPMDParams.task`` -- ``Text``, default ``"gradient"``; ``schema/Potentials.capnp:1893``
* ``cpmdc:CPMDParams.title`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:1894``
* ``cpmdc:CPMDParams.memoryMb`` -- ``UInt32``, default ``0``; ``schema/Potentials.capnp:1895``
* ``cpmdc:CPMDParams.scratchDir`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:1896``
* ``cpmdc:CPMDParams.permanentDir`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:1897``
* ``cpmdc:CPMDParams.cpmdRoot`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:1898``
* ``cpmdc:CPMDParams.enginePath`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:1899``
* ``cpmdc:CPMDParams.inputBlocks`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1900``
* ``cpmdc:CPMDParams.inputSections`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1901``
* ``cpmdc:CommonMethodSpec.xcFunctionals`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1914``
* ``cpmdc:CommonMethodSpec.basisSet`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:1915``
* ``cpmdc:CommonMethodSpec.planewaveCutoffEv`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1916``
* ``cpmdc:CommonMethodSpec.charge`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1917``
* ``cpmdc:CommonMethodSpec.spinMultiplicity`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1918``
* ``cpmdc:CommonMethodSpec.scfEnergyToleranceEv`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1919``
* ``cpmdc:CommonMethodSpec.scfMaxIterations`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1920``
* ``cpmdc:CommonMethodSpec.kMesh`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1921``
* ``cpmdc:CommonMethodSpec.smearing`` -- ``Smearing``, default ``(no source default)``; ``schema/Potentials.capnp:1922``
* ``cpmdc:CommonMethodSpec.vanDerWaalsMethod`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:1923``
* ``cpmdc:CommonMethodSpec.relativityMethod`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:1924``
* ``cpmdc:CommonMethodSpec.vanDerWaalsS6`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1925``
* ``cpmdc:Smearing.kind`` -- ``Kind``, default ``none``; ``schema/Potentials.capnp:1929``
* ``cpmdc:Smearing.widthEv`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1930``
* ``cpmdc:MetatomicParams.modelPath`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1946``
* ``cpmdc:MetatomicParams.device`` -- ``Text``, default ``"cpu"``; ``schema/Potentials.capnp:1947``
* ``cpmdc:MetatomicParams.extensionsDirectory`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:1948``
* ``cpmdc:MetatomicParams.checkConsistency`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1949``
* ``cpmdc:MetatomicParams.uncertaintyThreshold`` -- ``Float64``, default ``-1.0``; ``schema/Potentials.capnp:1950``
* ``cpmdc:MetatomicParams.dtypeOverride`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:1951``
* ``cpmdc:MetatomicParams.outputs`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1952``
* ``cpmdc:Output.name`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1959``
* ``cpmdc:Output.perAtom`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:1960``
* ``cpmdc:Output.explicitGradients`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1961``
* ``cpmdc:UmaParams.modelPath`` -- ``Text``, default ``(no source default)``; ``schema/Potentials.capnp:1971``
* ``cpmdc:UmaParams.taskName`` -- ``Text``, default ``"omol"``; ``schema/Potentials.capnp:1972``
* ``cpmdc:UmaParams.device`` -- ``Text``, default ``"cpu"``; ``schema/Potentials.capnp:1973``
* ``cpmdc:UmaParams.charge`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1974``
* ``cpmdc:UmaParams.spin`` -- ``Int32``, default ``1``; ``schema/Potentials.capnp:1975``
* ``cpmdc:UmaParams.cutoff`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:1976``
* ``cpmdc:UmaParams.maxNeighbors`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:1977``
* ``cpmdc:LammpsParams.unitsStyle`` -- ``Text``, default ``"metal"``; ``schema/Potentials.capnp:1989``
* ``cpmdc:LammpsParams.atomStyle`` -- ``Text``, default ``"atomic"``; ``schema/Potentials.capnp:1990``
* ``cpmdc:LammpsParams.pairStyle`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:1991``
* ``cpmdc:LammpsParams.pairCoeffs`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1992``
* ``cpmdc:LammpsParams.typeToAtomicNumber`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1993``
* ``cpmdc:LammpsParams.masses`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1994``
* ``cpmdc:LammpsParams.newtonPair`` -- ``Bool``, default ``true``; ``schema/Potentials.capnp:1995``
* ``cpmdc:LammpsParams.boundary`` -- ``Text``, default ``"p p p"``; ``schema/Potentials.capnp:1996``
* ``cpmdc:LammpsParams.extraSetup`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:1997``
* ``cpmdc:LammpsParams.suffix`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:1998``
* ``cpmdc:NWChemDplotStanza.title`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:2004``
* ``cpmdc:NWChemDplotStanza.gaussianCube`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:2005``
* ``cpmdc:NWChemDplotStanza.civecs`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:2006``
* ``cpmdc:NWChemDplotStanza.limitXyz`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2007``
* ``cpmdc:NWChemDplotStanza.spin`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:2008``
* ``cpmdc:NWChemDplotStanza.orbitals`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2009``
* ``cpmdc:NWChemDplotStanza.output`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:2010``
* ``cpmdc:NWChemDplotStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2011``
* ``cpmdc:NWChemEspStanza.recalculate`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2017``
* ``cpmdc:NWChemEspStanza.rangeFactor`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2018``
* ``cpmdc:NWChemEspStanza.probe`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2019``
* ``cpmdc:NWChemEspStanza.spacing`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2020``
* ``cpmdc:NWChemEspStanza.restrain`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2021``
* ``cpmdc:NWChemEspStanza.restrainHfree`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2022``
* ``cpmdc:NWChemEspStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2023``
* ``cpmdc:CPMDPropSection.dipoleMoment`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2031``
* ``cpmdc:CPMDPropSection.localize`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2032``
* ``cpmdc:CPMDPropSection.polarizability`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2033``
* ``cpmdc:CPMDPropSection.cubecenter`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2034``
* ``cpmdc:CPMDPropSection.cubefileDensity`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2035``
* ``cpmdc:CPMDPropSection.cubefileOrbitals`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2036``
* ``cpmdc:CPMDPropSection.chargesGaussian`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2037``
* ``cpmdc:CPMDPropSection.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2038``
* ``cpmdc:CPMDLinresSection.convergence`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2044``
* ``cpmdc:CPMDLinresSection.maxSteps`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2045``
* ``cpmdc:CPMDLinresSection.hthrs`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2046``
* ``cpmdc:CPMDLinresSection.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2047``
* ``cpmdc:CPMDPimdSection.replicas`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2053``
* ``cpmdc:CPMDPimdSection.facmass`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2054``
* ``cpmdc:CPMDPimdSection.centroidDynamics`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2055``
* ``cpmdc:CPMDPimdSection.normalModes`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2056``
* ``cpmdc:CPMDPimdSection.staging`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2057``
* ``cpmdc:CPMDPimdSection.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2058``
* ``cpmdc:CPMDPathSection.replicaNumber`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2064``
* ``cpmdc:CPMDPathSection.nebSpring`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2065``
* ``cpmdc:CPMDPathSection.factor`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2066``
* ``cpmdc:CPMDPathSection.nloop`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2067``
* ``cpmdc:CPMDPathSection.alpha`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2068``
* ``cpmdc:CPMDPathSection.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2069``
* ``cpmdc:CPMDTddftSection.states`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2075``
* ``cpmdc:CPMDTddftSection.tammDancoff`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2076``
* ``cpmdc:CPMDTddftSection.diagonalizer`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:2077``
* ``cpmdc:CPMDTddftSection.convergence`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2078``
* ``cpmdc:CPMDTddftSection.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2079``
* ``cpmdc:NWChemQmdStanza.nstepNucl`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2085``
* ``cpmdc:NWChemQmdStanza.dtNucl`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2086``
* ``cpmdc:NWChemQmdStanza.targTemp`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2087``
* ``cpmdc:NWChemQmdStanza.thermostat`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:2088``
* ``cpmdc:NWChemQmdStanza.thermostatParameter`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2089``
* ``cpmdc:NWChemQmdStanza.randomSeed`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2090``
* ``cpmdc:NWChemQmdStanza.comStep`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2091``
* ``cpmdc:NWChemQmdStanza.printXyz`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2092``
* ``cpmdc:NWChemQmdStanza.linear`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2093``
* ``cpmdc:NWChemQmdStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2094``
* ``cpmdc:NWChemRamanStanza.normalMode`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2100``
* ``cpmdc:NWChemRamanStanza.dynamic`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2101``
* ``cpmdc:NWChemRamanStanza.low`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2102``
* ``cpmdc:NWChemRamanStanza.high`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2103``
* ``cpmdc:NWChemRamanStanza.steps`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2104``
* ``cpmdc:NWChemRamanStanza.fieldFrequency`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2105``
* ``cpmdc:NWChemRamanStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2106``
* ``cpmdc:NWChemFonStanza.partial`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2112``
* ``cpmdc:NWChemFonStanza.electrons`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2113``
* ``cpmdc:NWChemFonStanza.filled`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2114``
* ``cpmdc:NWChemFonStanza.alphaOnly`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2115``
* ``cpmdc:NWChemFonStanza.temperature`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2116``
* ``cpmdc:NWChemFonStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2117``
* ``cpmdc:CPMDRespSection.restraintStrength`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2125``
* ``cpmdc:CPMDRespSection.hyperbolic`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2126``
* ``cpmdc:CPMDRespSection.tightness`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2127``
* ``cpmdc:CPMDRespSection.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2128``
* ``cpmdc:CPMDExteSection.externalField`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2134``
* ``cpmdc:CPMDExteSection.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2135``
* ``cpmdc:CPMDVectorsSection.newOrtho`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2141``
* ``cpmdc:CPMDVectorsSection.overlap`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2142``
* ``cpmdc:CPMDVectorsSection.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2143``
* ``cpmdc:NWChemNebStanza.nbeads`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2149``
* ``cpmdc:NWChemNebStanza.kbeads`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2150``
* ``cpmdc:NWChemNebStanza.maxiter`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2151``
* ``cpmdc:NWChemNebStanza.stepsize`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2152``
* ``cpmdc:NWChemNebStanza.trust`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2153``
* ``cpmdc:NWChemNebStanza.nhist`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2154``
* ``cpmdc:NWChemNebStanza.algorithm`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2155``
* ``cpmdc:NWChemNebStanza.reset`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2156``
* ``cpmdc:NWChemNebStanza.convergence`` -- ``Convergence``, default ``unspecified``; ``schema/Potentials.capnp:2157``
* ``cpmdc:NWChemNebStanza.gmax`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2158``
* ``cpmdc:NWChemNebStanza.grms`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2159``
* ``cpmdc:NWChemNebStanza.xmax`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2160``
* ``cpmdc:NWChemNebStanza.xrms`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2161``
* ``cpmdc:NWChemNebStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2162``
* ``cpmdc:NWChemMepgsStanza.stride`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2175``
* ``cpmdc:NWChemMepgsStanza.maxmep`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2176``
* ``cpmdc:NWChemMepgsStanza.maxiter`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2177``
* ``cpmdc:NWChemMepgsStanza.inhess`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2178``
* ``cpmdc:NWChemMepgsStanza.evib`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2179``
* ``cpmdc:NWChemMepgsStanza.direction`` -- ``Direction``, default ``both``; ``schema/Potentials.capnp:2180``
* ``cpmdc:NWChemMepgsStanza.opttol`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2181``
* ``cpmdc:NWChemMepgsStanza.eprec`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2182``
* ``cpmdc:NWChemMepgsStanza.xyz`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2183``
* ``cpmdc:NWChemMepgsStanza.mswg`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2184``
* ``cpmdc:NWChemMepgsStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2185``
* ``cpmdc:NWChemTroptStanza.opttol`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2197``
* ``cpmdc:NWChemTroptStanza.eprec`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2198``
* ``cpmdc:NWChemTroptStanza.trust`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2199``
* ``cpmdc:NWChemTroptStanza.maxiter`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2200``
* ``cpmdc:NWChemTroptStanza.inhess`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2201``
* ``cpmdc:NWChemTroptStanza.lbfgs`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2202``
* ``cpmdc:NWChemTroptStanza.mh`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2203``
* ``cpmdc:NWChemTroptStanza.linopt`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2204``
* ``cpmdc:NWChemTroptStanza.qstep`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:2205``
* ``cpmdc:NWChemTroptStanza.moddir`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2206``
* ``cpmdc:NWChemTroptStanza.modsad`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2207``
* ``cpmdc:NWChemTroptStanza.redoautoz`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2208``
* ``cpmdc:NWChemTroptStanza.convergence`` -- ``Convergence``, default ``unspecified``; ``schema/Potentials.capnp:2209``
* ``cpmdc:NWChemTroptStanza.gmax`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2210``
* ``cpmdc:NWChemTroptStanza.grms`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2211``
* ``cpmdc:NWChemTroptStanza.xmax`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2212``
* ``cpmdc:NWChemTroptStanza.xrms`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2213``
* ``cpmdc:NWChemTroptStanza.xyz`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2214``
* ``cpmdc:NWChemTroptStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2215``
* ``cpmdc:NWChemMetadynamicsCv.kind`` -- ``Kind``, default ``bond``; ``schema/Potentials.capnp:2229``
* ``cpmdc:NWChemMetadynamicsCv.atoms`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2230``
* ``cpmdc:NWChemMetadynamicsCv.index1`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2231``
* ``cpmdc:NWChemMetadynamicsCv.index2`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2232``
* ``cpmdc:NWChemMetadynamicsCv.weight`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2233``
* ``cpmdc:NWChemMetadynamicsCv.sigma`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2234``
* ``cpmdc:NWChemMetadynamicsCv.rangeLow`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2235``
* ``cpmdc:NWChemMetadynamicsCv.rangeHigh`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2236``
* ``cpmdc:NWChemMetadynamicsCv.nrange`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2237``
* ``cpmdc:NWChemMetadynamicsCv.n`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2238``
* ``cpmdc:NWChemMetadynamicsCv.m`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2239``
* ``cpmdc:NWChemMetadynamicsCv.r0`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2240``
* ``cpmdc:NWChemMetadynamicsStanza.cvs`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2252``
* ``cpmdc:NWChemMetadynamicsStanza.tempered`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2253``
* ``cpmdc:NWChemMetadynamicsStanza.boundary`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2254``
* ``cpmdc:NWChemMetadynamicsStanza.potentialFilename`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:2255``
* ``cpmdc:NWChemMetadynamicsStanza.printShift`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2256``
* ``cpmdc:NWChemMetadynamicsStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2257``
* ``cpmdc:NWChemCellOptimizeStanza.cellName`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:2264``
* ``cpmdc:NWChemCellOptimizeStanza.strategy`` -- ``Strategy``, default ``unspecified``; ``schema/Potentials.capnp:2265``
* ``cpmdc:NWChemCellOptimizeStanza.optimizeLattice`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2266``
* ``cpmdc:NWChemCellOptimizeStanza.optimizeLatticeVectors`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2267``
* ``cpmdc:NWChemCellOptimizeStanza.latticeTolerances`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2268``
* ``cpmdc:NWChemCellOptimizeStanza.cycles`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2269``
* ``cpmdc:NWChemCellOptimizeStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2270``
* ``cpmdc:NWChemRismStanza.permittivity`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2282``
* ``cpmdc:NWChemRismStanza.tau`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2283``
* ``cpmdc:NWChemRismStanza.temp`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2284``
* ``cpmdc:NWChemRismStanza.tol`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2285``
* ``cpmdc:NWChemRismStanza.lambda`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2286``
* ``cpmdc:NWChemRismStanza.diis`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2287``
* ``cpmdc:NWChemRismStanza.ngrid`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2288``
* ``cpmdc:NWChemRismStanza.closure`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:2289``
* ``cpmdc:NWChemRismStanza.vdwRule`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:2290``
* ``cpmdc:NWChemRismStanza.vdwParameters`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:2291``
* ``cpmdc:NWChemRismStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2292``
* ``cpmdc:NWChemDimQmStanza.frequency`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2298``
* ``cpmdc:NWChemDimQmStanza.algorithm`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2299``
* ``cpmdc:NWChemDimQmStanza.tolerance`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2300``
* ``cpmdc:NWChemDimQmStanza.efield`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2301``
* ``cpmdc:NWChemDimQmStanza.localfield`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2302``
* ``cpmdc:NWChemDimQmStanza.noresp`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2303``
* ``cpmdc:NWChemDimQmStanza.screen`` -- ``Screen``, default ``unspecified``; ``schema/Potentials.capnp:2304``
* ``cpmdc:NWChemDimQmStanza.screenFactor`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2305``
* ``cpmdc:NWChemDimQmStanza.noseed`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2306``
* ``cpmdc:NWChemDimQmStanza.debug`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2307``
* ``cpmdc:NWChemDimQmStanza.printAtomicDipoles`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2308``
* ``cpmdc:NWChemDimQmStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2309``
* ``cpmdc:NWChemGwStanza.evgw`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2321``
* ``cpmdc:NWChemGwStanza.evgw0`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2322``
* ``cpmdc:NWChemGwStanza.eviter`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2323``
* ``cpmdc:NWChemGwStanza.method`` -- ``Method``, default ``unspecified``; ``schema/Potentials.capnp:2324``
* ``cpmdc:NWChemGwStanza.ngl`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2325``
* ``cpmdc:NWChemGwStanza.solver`` -- ``Solver``, default ``unspecified``; ``schema/Potentials.capnp:2326``
* ``cpmdc:NWChemGwStanza.qpiter`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2327``
* ``cpmdc:NWChemGwStanza.thresholdEv`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2328``
* ``cpmdc:NWChemGwStanza.occAlpha`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2329``
* ``cpmdc:NWChemGwStanza.virAlpha`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2330``
* ``cpmdc:NWChemGwStanza.occBeta`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2331``
* ``cpmdc:NWChemGwStanza.virBeta`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2332``
* ``cpmdc:NWChemGwStanza.first`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2333``
* ``cpmdc:NWChemGwStanza.ncap`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2334``
* ``cpmdc:NWChemGwStanza.eta`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2335``
* ``cpmdc:NWChemGwStanza.rpa`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2336``
* ``cpmdc:NWChemGwStanza.diag`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2337``
* ``cpmdc:NWChemGwStanza.core`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2338``
* ``cpmdc:NWChemGwStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2339``
* ``cpmdc:NWChemEtransStanza.tol2e`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2355``
* ``cpmdc:NWChemEtransStanza.fock`` -- ``NWChemToggle``, default ``unspecified``; ``schema/Potentials.capnp:2356``
* ``cpmdc:NWChemEtransStanza.fmo`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2357``
* ``cpmdc:NWChemEtransStanza.vectorsReactant`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:2358``
* ``cpmdc:NWChemEtransStanza.vectorsProduct`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:2359``
* ``cpmdc:NWChemEtransStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2360``
* ``cpmdc:NWChemStringStanza.nbeads`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2366``
* ``cpmdc:NWChemStringStanza.maxiter`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2367``
* ``cpmdc:NWChemStringStanza.stepsize`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2368``
* ``cpmdc:NWChemStringStanza.tol`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2369``
* ``cpmdc:NWChemStringStanza.interpol`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2370``
* ``cpmdc:NWChemStringStanza.nhist`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2371``
* ``cpmdc:NWChemStringStanza.algorithm`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2372``
* ``cpmdc:NWChemStringStanza.printShift`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2373``
* ``cpmdc:NWChemStringStanza.freeze1`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2374``
* ``cpmdc:NWChemStringStanza.freezen`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2375``
* ``cpmdc:NWChemStringStanza.hasmiddle`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2376``
* ``cpmdc:NWChemStringStanza.impose`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2377``
* ``cpmdc:NWChemStringStanza.reset`` -- ``Bool``, default ``false``; ``schema/Potentials.capnp:2378``
* ``cpmdc:NWChemStringStanza.xyzPath`` -- ``Text``, default ``""``; ``schema/Potentials.capnp:2379``
* ``cpmdc:NWChemStringStanza.mode`` -- ``Mode``, default ``unspecified``; ``schema/Potentials.capnp:2380``
* ``cpmdc:NWChemStringStanza.directives`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2381``
* ``cpmdc:NWChemCdftConstraint.firstAtomStart`` -- ``Int32``, default ``(no source default)``; ``schema/Potentials.capnp:2392``
* ``cpmdc:NWChemCdftConstraint.firstAtomEnd`` -- ``Int32``, default ``(no source default)``; ``schema/Potentials.capnp:2393``
* ``cpmdc:NWChemCdftConstraint.secondAtomStart`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2394``
* ``cpmdc:NWChemCdftConstraint.secondAtomEnd`` -- ``Int32``, default ``0``; ``schema/Potentials.capnp:2395``
* ``cpmdc:NWChemCdftConstraint.kind`` -- ``Kind``, default ``charge``; ``schema/Potentials.capnp:2396``
* ``cpmdc:NWChemCdftConstraint.value`` -- ``Float64``, default ``(no source default)``; ``schema/Potentials.capnp:2397``
* ``cpmdc:NWChemCdftSpec.constraints`` -- ``List``, default ``(no source default)``; ``schema/Potentials.capnp:2407``
* ``cpmdc:NWChemCdftSpec.convergence`` -- ``Float64``, default ``0.0``; ``schema/Potentials.capnp:2408``
* ``cpmdc:NWChemCdftSpec.population`` -- ``Population``, default ``unspecified``; ``schema/Potentials.capnp:2409``
* ``cpmdc:PotentialConfig.none`` -- ``Void``, default ``(no source default)``; ``schema/Potentials.capnp:2431``
* ``cpmdc:PotentialConfig.nwchem`` -- ``NWChemParams``, default ``(no source default)``; ``schema/Potentials.capnp:2432``
* ``cpmdc:PotentialConfig.cpmd`` -- ``CPMDParams``, default ``(no source default)``; ``schema/Potentials.capnp:2433``
* ``cpmdc:PotentialConfig.metatomic`` -- ``MetatomicParams``, default ``(no source default)``; ``schema/Potentials.capnp:2434``
* ``cpmdc:PotentialConfig.lammps`` -- ``LammpsParams``, default ``(no source default)``; ``schema/Potentials.capnp:2435``
* ``cpmdc:PotentialConfig.common`` -- ``CommonMethodSpec``, default ``(no source default)``; ``schema/Potentials.capnp:2440``
