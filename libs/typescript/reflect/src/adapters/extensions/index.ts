// Extension adapters (port of libs/rust/reflect/src/adapters/extensions/*):
// format-specific helpers living only in the adapters layer (ADR 0002).

export { fromJsonStr, fromYamlStr, fromTomlStr, fromStrByFormat } from "./deser.js";
