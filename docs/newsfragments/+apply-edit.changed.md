`apply_edit` and `rgconf_apply_edit` check the type and the range of a value as the loader of a file does, and store it with the type of the parameter. A text such as `fast` for a number is an error now.
`EditOrigin` has every origin of the schema enumeration and is `#[non_exhaustive]`.
