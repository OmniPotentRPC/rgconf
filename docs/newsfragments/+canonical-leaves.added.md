`rgconf::canonical` gives the canonical form of a Cap'n Proto message, as the encoding specification defines it and as `capnp convert binary:canonical` writes it.
`ProvenanceLog::append_message` logs a message in that form as an `rgconf-leaf/v3` leaf with its type id, so the leaf does not depend on how the message was built or sent.
