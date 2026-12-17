# Copyright 2023--present rgconf developers

project(
    'rgconf',
    'c',
    version: '0.4.0',
    meson_version: '>=1.3.0',
    default_options: ['warning_level=3'],
    license: 'MIT',
)

rgconf_schema_dir = meson.current_source_dir() / 'crates/rgconf-core/schema'
rgconf_common_schema = files('crates/rgconf-core/schema/common.capnp')
rgconf_potential_schema = files('crates/rgconf-core/schema/potential.capnp')
rgconf_gpridge_schema = files('crates/rgconf-core/schema/gpridge.capnp')
rgconf_eon_schema = files('crates/rgconf-core/schema/eon.capnp')
rgconf_root_schema = files('crates/rgconf-core/schema/rgconf.capnp')

rgconf_schema_files = files(
    'crates/rgconf-core/schema/band.capnp',
    'crates/rgconf-core/schema/common.capnp',
    'crates/rgconf-core/schema/convergence.capnp',
    'crates/rgconf-core/schema/descriptor.capnp',
    'crates/rgconf-core/schema/dynamics.capnp',
    'crates/rgconf-core/schema/eon.capnp',
    'crates/rgconf-core/schema/gpridge.capnp',
    'crates/rgconf-core/schema/minmode.capnp',
    'crates/rgconf-core/schema/optimizer.capnp',
    'crates/rgconf-core/schema/potential.capnp',
    'crates/rgconf-core/schema/provenance.capnp',
    'crates/rgconf-core/schema/rate.capnp',
    'crates/rgconf-core/schema/refine.capnp',
    'crates/rgconf-core/schema/rgconf.capnp',
    'crates/rgconf-core/schema/surrogate.capnp',
)

install_data(
    rgconf_schema_files,
    install_dir: get_option('datadir') / 'rgconf' / 'schema',
)

rgconf_schema_dep = declare_dependency(
    variables: {
        'schemadir': rgconf_schema_dir,
        'potential_schema': rgconf_schema_dir / 'potential.capnp',
        'common_schema': rgconf_schema_dir / 'common.capnp',
        'gpridge_schema': rgconf_schema_dir / 'gpridge.capnp',
        'eon_schema': rgconf_schema_dir / 'eon.capnp',
    },
)
meson.override_dependency('rgconf-schema', rgconf_schema_dep)

if not get_option('schema_only')
    fs = import('fs')
    cargo_prog = find_program('cargo', required: true)
    rustc_prog = find_program('rustc', required: true)
    py = find_program('python3', 'python')
    cc = meson.get_compiler('c')

    rust_host = ''
    foreach line : run_command(rustc_prog, '-vV', check: true).stdout().split('\n')
        if line.startswith('host: ')
            rust_host = line.substring(6).strip()
        endif
    endforeach
    linker_key = '-'
    linker = '-'
    if rust_host != '' and cc.get_argument_syntax() != 'msvc'
        linker_key = 'CARGO_TARGET_' + rust_host.to_upper().replace('-', '_') + '_LINKER'
        foreach tok : cc.cmd_array()
            if not tok.startswith('-') and not tok.endswith('sccache') and not tok.endswith('ccache') and not tok.endswith('distcc')
                linker = tok
                break
            endif
        endforeach
    endif

    so_name = host_machine.system() == 'darwin' ? 'librgconf_c_abi.dylib' : 'librgconf_c_abi.so'
    profile = get_option('buildtype') == 'debug' ? 'debug' : 'release'

    rgconf_cargo = custom_target(
        'rgconf-cargo',
        input: files('Cargo.toml', 'crates/rgconf-c-abi/src/lib.rs', 'include/rgconf.h'),
        output: [so_name, 'librgconf_c_abi.a'],
        command: [
            py,
            files('scripts/meson_cargo_build.py'),
            cargo_prog.full_path(),
            meson.current_source_dir(),
            meson.current_build_dir() / 'cargo-target',
            profile,
            so_name,
            'librgconf_c_abi.a',
            '@OUTPUT0@',
            '@OUTPUT1@',
            linker_key,
            linker,
        ],
        install: true,
        install_dir: get_option('libdir'),
        build_by_default: true,
        build_always_stale: true,
    )

    install_headers('include/rgconf.h')

    rgconf_dep = declare_dependency(
        include_directories: include_directories('include'),
        link_with: rgconf_cargo[0],
        variables: {
            'schemadir': rgconf_schema_dir,
        },
    )
    meson.override_dependency('rgconf', rgconf_dep)

    import('pkgconfig').generate(
        name: 'rgconf',
        description: 'Shared parameter resolver C ABI',
        libraries: ['-L${libdir}', '-lrgconf_c_abi'],
        variables: ['schemadir=${datadir}/rgconf/schema'],
        version: meson.project_version(),
    )

    if not meson.is_subproject()
        abi_smoke = executable(
            'abi_smoke',
            'tests/c/abi_smoke.c',
            dependencies: [rgconf_dep],
            build_rpath: meson.current_build_dir(),
        )
        test('abi-smoke', abi_smoke)
    endif
endif
