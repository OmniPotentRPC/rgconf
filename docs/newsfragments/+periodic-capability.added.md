`Capabilities.periodic` is `PeriodicSupport` at ordinal 21, default
`unknown`. A server that predates the field does not write it, and a
server that answers `unknown` leaves it at the default, so a client
reading either reply gets `unknown`. `supported` means the potential
applies periodic boundaries, and `unsupported` means it does not. The
potentials schema protocol minor is 6. The members before this field
keep their ordinals.
