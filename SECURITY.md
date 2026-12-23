# Security Policy

## Supported versions

Security fixes are released on the newest `vX.Y.Z` tag of `main` and on
crates.io and PyPI. Please upgrade to the newest release before you report a
problem that `CHANGELOG.md` already lists as fixed.

## Reporting a vulnerability

Please do not open a public GitHub issue for a vulnerability that is not fixed.
Write to the maintainer, Rohit Goswami, at `rgoswami@ieee.org` and include:

- the affected version, tag or commit;
- the steps that reproduce the problem, or a minimal example;
- the effect you observed and, if you have one, a proposed fix.

A report is answered within two working days and gets a first assessment within
five working days.

## Scope

In scope are

- memory-safety problems that the safe Rust interface, the Python module or the
  documented C interface (`include/rgconf.h`) can reach;
- the socket of a run (`rgconf::steer`): a way in for another user, or a request
  that ends the run;
- the archive of a run (`rgconf::archive`): a check that passes although a file,
  the log or the key is another one;
- the value of a secret that gets into a log, a message or a snapshot.

Out of scope is use of the C interface outside its contract, such as freeing a
string twice, and what a program of the same user can do: the socket of a run
trusts every one of them.
