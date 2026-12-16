# NestRS class-transformer macros

Use the `TransformDto` derive re-exported by `nestrs-class-transformer`.
You must explicitly register the DTO's metadata before transforming values:

```rust
use class_transformer::TransformDto;

#[derive(TransformDto)]
#[exclude]
struct UserDto {
    #[expose(name = "displayName")]
    name: String,
    #[expose(groups = ["staff"], to_plain_only)]
    internal_label: String,
}

UserDto::register_transformer_metadata();
```

`#[exclude]` at the type level selects exclude-all behavior. Field-level
`#[expose]` accepts `name`, `groups`, `since`, `until`, and direction flags.
Field-level `#[exclude]` accepts direction flags (`to_class_only` /
`to_plain_only`, also spelled `toClassOnly` / `toPlainOnly`).

The derive registers transformer metadata; it does not derive Serde traits or
change how missing fields are deserialized. For fields omitted by an input
projection, use optional fields or declare Serde defaults where appropriate.
