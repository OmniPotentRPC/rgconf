// Copyright 2023--present rgconf developers
//
// Nanobind extension in the rgsaddle style: the module links the rgconf C ABI
// and does not reimplement resolution. Build it with CMake when nanobind is
// installed. The PyO3 crate under python/ is the binding cargo tests build.

#include <nanobind/nanobind.h>
#include <nanobind/stl/string.h>
#include <nanobind/stl/vector.h>

#include <string>
#include <vector>

#include "rgconf.h"

namespace nb = nanobind;

namespace {

struct OwnedOut {
    char *ptr;
    explicit OwnedOut(char *p) noexcept : ptr(p) {}
    ~OwnedOut() noexcept { rgconf_free(ptr); }
    OwnedOut(const OwnedOut &) = delete;
    OwnedOut &operator=(const OwnedOut &) = delete;
};

void reject_nul(const std::string &value, const char *what) {
    if (value.find('\0') != std::string::npos) {
        std::string message = std::string(what) + " contains an interior NUL byte";
        throw nb::value_error(message.c_str());
    }
}

std::string take_output(int code, char *out, const char *fallback) {
    OwnedOut owned(out);
    if (code != 0 || owned.ptr == nullptr) {
        const char *err = rgconf_last_error();
        std::string message =
            (err != nullptr && err[0] != '\0') ? std::string(err) : std::string(fallback);
        throw nb::value_error(message.c_str());
    }
    return std::string(owned.ptr);
}

}  // namespace

NB_MODULE(_core, m) {
    m.def("abi_version", []() { return rgconf_abi_version(); });
    auto bind_resolver = [&m](const char *name, auto resolve) {
        m.def(name, [resolve](const std::string &profile, const std::string &text, const std::string &path) {
            reject_nul(profile, "profile");
            reject_nul(text, "text");
            reject_nul(path, "path");
            char *out = nullptr;
            int code = resolve(profile.c_str(), text.c_str(), path.c_str(), &out);
            return take_output(code, out, "resolve failed");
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
    bind_resolver("resolve_lineb_sections_json", rgconf_resolve_lineb_sections_json);
    m.def(
        "resolve_toml_with_cli_json",
        [](const std::string &profile, const std::string &text, const std::vector<std::string> &argv,
           const std::string &path) {
            reject_nul(profile, "profile");
            reject_nul(text, "text");
            reject_nul(path, "path");
            if (argv.size() > 4096) {
                throw nb::value_error("argc exceeds 4096");
            }
            std::vector<const char *> ptrs;
            ptrs.reserve(argv.size());
            for (const std::string &arg : argv) {
                reject_nul(arg, "argv");
                ptrs.push_back(arg.c_str());
            }
            char *out = nullptr;
            int code = rgconf_resolve_toml_with_cli_json(
                profile.c_str(), text.c_str(), path.c_str(), static_cast<int>(argv.size()),
                ptrs.empty() ? nullptr : ptrs.data(), &out);
            return take_output(code, out, "resolve_toml_with_cli failed");
        },
        nb::arg("profile"), nb::arg("text"), nb::arg("argv"), nb::arg("path"));
    m.def("catalog_json", []() {
        char *out = nullptr;
        int code = rgconf_catalog_json(&out);
        return take_output(code, out, "catalog failed");
    });
    m.def("profile_defaults_json", [](const std::string &profile) {
        reject_nul(profile, "profile");
        char *out = nullptr;
        int code = rgconf_profile_defaults_json(profile.c_str(), &out);
        return take_output(code, out, "profile defaults failed");
    });
    m.def(
        "apply_edit",
        [](const std::string &profile, const std::string &key, const std::string &value, int checkpoint) {
            reject_nul(profile, "profile");
            reject_nul(key, "key");
            reject_nul(value, "value");
            char *out = nullptr;
            int code = rgconf_apply_edit(profile.c_str(), key.c_str(), value.c_str(), checkpoint, &out);
            return take_output(code, out, "apply_edit failed");
        },
        nb::arg("profile"), nb::arg("key"), nb::arg("value"), nb::arg("checkpoint"));
}
