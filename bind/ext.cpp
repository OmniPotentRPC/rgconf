// Copyright 2023--present rgconf developers
//
// Nanobind extension in the rgsaddle style: the module links the rgconf C ABI
// and does not reimplement resolution. Build it with CMake when nanobind is
// installed. The PyO3 crate under python/ is the binding cargo tests build.

#include <nanobind/nanobind.h>
#include <nanobind/stl/string.h>

#include "rgconf.h"

namespace nb = nanobind;

NB_MODULE(_core, m) {
    m.def("abi_version", []() { return rgconf_abi_version(); });
    auto bind_resolver = [&m](const char *name, auto resolve) {
        m.def(name, [resolve](const std::string &profile, const std::string &text, const std::string &path) {
        char *out = nullptr;
        int code = resolve(profile.c_str(), text.c_str(), path.c_str(), &out);
        if (code != 0) {
            std::string message = rgconf_last_error();
            throw nb::value_error(message.c_str());
        }
        std::string body = out == nullptr ? std::string() : std::string(out);
        rgconf_free(out);
        return body;
        });
    };
    bind_resolver("resolve_ini", rgconf_resolve_ini);
    bind_resolver("resolve_ini_fields_json", rgconf_resolve_ini_fields_json);
    bind_resolver("resolve_ini_detailed_json", rgconf_resolve_ini_detailed_json);
    bind_resolver("resolve_toml", rgconf_resolve_toml);
    bind_resolver("resolve_toml_fields_json", rgconf_resolve_toml_fields_json);
    bind_resolver("resolve_toml_detailed_json", rgconf_resolve_toml_detailed_json);
    bind_resolver("resolve_json_fields_json", rgconf_resolve_json_fields_json);
    bind_resolver("resolve_lineb_ini_fields_json", rgconf_resolve_lineb_ini_fields_json);
    m.def("catalog_json", []() {
        char *out = nullptr;
        if (rgconf_catalog_json(&out) != 0) {
            std::string message = rgconf_last_error();
            throw nb::value_error(message.c_str());
        }
        std::string body = out == nullptr ? std::string() : std::string(out);
        rgconf_free(out);
        return body;
    });
    m.def("profile_defaults_json", [](const std::string &profile) {
        char *out = nullptr;
        if (rgconf_profile_defaults_json(profile.c_str(), &out) != 0) {
            std::string message = rgconf_last_error();
            throw nb::value_error(message.c_str());
        }
        std::string body = out == nullptr ? std::string() : std::string(out);
        rgconf_free(out);
        return body;
    });
}
