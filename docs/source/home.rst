
:orphan:

========
Overview
========

``rgconf`` is the parameter-resolution and provenance library for the
OmniPotentRPC and TheochemUI stack. Fifteen bundled Cap'n Proto schemas define
1,803 canonical parameters across 45 domains. A Rust resolver folds 8 layers
(schema defaults, compatibility profiles, configuration files, environment
variables, command-line flags, and live runtime edits) and records verifiable
RFC 9162 provenance leaves through the ``rfc9162`` crate.

This page is kept for backward compatibility with earlier links to
``/home.html``. Start from the main documentation landing page at
:doc:`/index`, or jump directly to a section:

- **Tutorials**: :doc:`/tutorials/resolve`,
  :doc:`/tutorials/getting-started-rust`,
  :doc:`/tutorials/getting-started-python-c`,
  :doc:`/tutorials/fixed-energy-lineb`.

- **How-to guides**: :doc:`/howto/ecosystem-integration`,
  :doc:`/howto/extend-schema`, :doc:`/howto/archive-a-run`,
  :doc:`/howto/steer-a-run`, :doc:`/howto/deprecation`.

- **Reference**: :doc:`/reference/schemas`,
  :doc:`/reference/parameters`,
  :doc:`/reference/source-parameter-map`.

- **Explanation**: :doc:`/explanation/architecture`,
  :doc:`/explanation/precedence`,
  :doc:`/explanation/upstream`.
