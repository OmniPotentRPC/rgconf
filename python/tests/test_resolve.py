# Copyright 2023--present rgconf developers

from rgconf import (
    abi_version,
    apply_edit,
    catalog,
    profile_defaults,
    resolve_ini,
    resolve_json_fields,
    resolve_toml_fields,
    resolve_toml_with_cli,
)

ABI = (0 << 16) | (2 << 8) | 0


def test_abi_version_matches_header():
    assert abi_version() == ABI


def test_bad_profile_and_interior_nul_are_value_errors():
    import pytest

    with pytest.raises(ValueError):
        resolve_ini("not-a-profile", "", "x.ini")
    with pytest.raises(ValueError, match="NUL"):
        resolve_ini("eonLegacyIni", "a\0b", "x.ini")


def test_argv_must_be_a_sequence_of_strings():
    import pytest

    with pytest.raises(TypeError):
        resolve_toml_with_cli("gpridgeLegacyToml", "", "--max-iterations")
    from rgconf import _encode_c_str

    with pytest.raises(ValueError, match="NUL"):
        _encode_c_str("a\0b", "text")
    with pytest.raises(TypeError):
        _encode_c_str(1, "profile")


def test_resolve_ini_reads_optimizer_force():
    text = "[Optimizer]\nconverged_force = 0.03\n"
    body = resolve_ini("eonLegacyIni", text, "client.ini")
    assert "optimizer.convergence.forceToleranceEvPerAngstrom=0.03" in body


def test_native_extension_is_loaded():
    from rgconf import _core

    assert _core.resolve_ini
    assert _core.abi_version() == ABI


def test_native_resolution_exposes_instanton_defaults():
    from rgconf import _core

    lines = _core.resolve_ini("eonLegacyIni", "", "client.ini").splitlines()
    assert "instanton.numBeads=16 defaultValue" in lines


def test_resolved_fields_preserve_python_types():
    from rgconf import resolve_ini_fields

    fields = resolve_ini_fields("eonLegacyIni", "[Lineb]\ninterpolated_force_clock = true\n")
    assert fields["lineb.interpolatedForceClock"] is True
    assert type(fields["instanton.numBeads"]) is int
    assert type(fields["lineb.imageHessianStep"]) is float


def test_lineb_proposal_budget_is_independent_of_gp_fit_iterations():
    from rgconf import resolve_lineb_ini_fields

    fields = resolve_lineb_ini_fields(
        "eonLegacyIni",
        "[Lineb]\nsearch_model=gpridge\n[GPR Dimer]\ngpr_jitter_variance=0.03\n"
        "[band]\nmax_inner_iter=6\n[MorsePt]\ncutoff=5\n",
    )
    assert fields["lineb.searchModel"] == "gpridge"
    assert fields["gpridge.bandExtensions.maxInnerIterations"] == 6
    assert fields["surrogateGp.maxIterations"] == 400
    assert fields["surrogateGp.jitterVariance"] == 0.03


def test_eon_lineb_resolves_the_selected_potential():
    ini = "[Main]\njob = lineb\n[Potential]\npotential = morse_pt\n[Lineb]\nenergy = -0.55\n"
    resolved = resolve_ini("eonLegacyIni", ini)
    assert "potential.arm=morse " in resolved
    assert "lineb.energyEv=-0.55 " in resolved


def test_sections_of_a_host_resolve_like_its_ini():
    from rgconf import resolve_lineb_ini_fields, resolve_lineb_sections

    sections = '{"Lineb": {"search_model": "gpridge"}, "Unrelated": {"key": "1"}}'
    fields = resolve_lineb_sections("eonLegacyIni", sections)
    assert fields["lineb.searchModel"] == "gpridge"
    assert fields == resolve_lineb_ini_fields("eonLegacyIni", "[Lineb]\nsearch_model = gpridge\n")


def test_only_a_checkpoint_changes_the_job():
    import pytest

    change = ("rgconfCanonical", "runtime.job", "saddleSearch")
    with pytest.raises(ValueError, match="restartOnly"):
        apply_edit(*change)
    assert apply_edit(*change, checkpoint=True).startswith("runtime.job saddleSearch ")


def test_resolve_toml_with_cli_and_catalog_exports():
    toml_doc = "[run]\nmax_iterations = 25\n[oracle]\npotential = \"lj\"\n"
    fields = resolve_toml_fields("gpridgeLegacyToml", toml_doc, "gpr.toml")
    assert fields["band.convergence.maxIterations"] == 25

    detailed = resolve_toml_with_cli(
        "gpridgeLegacyToml",
        toml_doc,
        ["--max-iterations", "77"],
        "gpr.toml",
    )
    assert detailed["fields"]["band.convergence.maxIterations"]["value"] == 77
    assert detailed["fields"]["band.convergence.maxIterations"]["layer"] == "cliFlag"

    cat = catalog()
    assert cat["paramCount"] > 100
    defaults = profile_defaults("gpridgeLegacyToml")
    assert defaults["band.convergence.maxIterations"] == 200

    json_fields = resolve_json_fields(
        "eonLegacyIni",
        '{"Optimizer": {"converged_force": 0.025}}',
        "client.json",
    )
    assert json_fields["optimizer.convergence.forceToleranceEvPerAngstrom"] == 0.025
