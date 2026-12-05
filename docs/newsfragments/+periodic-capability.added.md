`Capabilities.periodic` is `PeriodicSupport` at ordinal 21, default
`unknown`. An older server never writes the field, and a client
reading a reply with it missing gets `unknown`. `supported` means the
potential applies periodic boundaries, and `unsupported` means it does
not. The potentials schema protocol minor is 6. The members before
this field keep their ordinals.
