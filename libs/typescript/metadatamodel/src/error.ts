// The module's one closed error vocabulary (port of
// libs/rust/metadatamodel/src/error.rs). Non-exhaustive by convention:
// consumers switch on `kind` with a catch-all.

export type MetadatamodelErrorKind =
  "InvalidModel" | "MissingProperty" | "CardinalityViolation" | "PathTemplateInvalid" | "GetColumnFields" | "FieldValue" | "Manipulation" | "Filter" | "Flatten" | "Unflatten" | "Address" | "Rows";

/** Everything that can go wrong in the metadatamodel module. */
export class MetadatamodelError extends Error {
  readonly kind: MetadatamodelErrorKind;
  readonly key: string | undefined;

  private constructor(kind: MetadatamodelErrorKind, message: string, key?: string) {
    super(message);
    this.name = "MetadatamodelError";
    this.kind = kind;
    this.key = key;
  }

  static invalidModel(message: string): MetadatamodelError {
    return new MetadatamodelError("InvalidModel", `invalid model: ${message}`);
  }
  static missingProperty(key: string): MetadatamodelError {
    return new MetadatamodelError("MissingProperty", `missing property: ${key}`, key);
  }
  static cardinalityViolation(message: string): MetadatamodelError {
    return new MetadatamodelError("CardinalityViolation", `cardinality violation: ${message}`);
  }
  static pathTemplateInvalid(message: string): MetadatamodelError {
    return new MetadatamodelError("PathTemplateInvalid", `path template invalid: ${message}`);
  }
  static getColumnFields(message: string): MetadatamodelError {
    return new MetadatamodelError("GetColumnFields", `get column fields failed: ${message}`);
  }
  static fieldValue(message: string): MetadatamodelError {
    return new MetadatamodelError("FieldValue", `field value: ${message}`);
  }
  static manipulation(message: string): MetadatamodelError {
    return new MetadatamodelError("Manipulation", `manipulation failed: ${message}`);
  }
  static filter(message: string): MetadatamodelError {
    return new MetadatamodelError("Filter", `filter failed: ${message}`);
  }
  static flatten(message: string): MetadatamodelError {
    return new MetadatamodelError("Flatten", `flatten failed: ${message}`);
  }
  static unflatten(message: string): MetadatamodelError {
    return new MetadatamodelError("Unflatten", `unflatten failed: ${message}`);
  }
  static address(message: string): MetadatamodelError {
    return new MetadatamodelError("Address", `address: ${message}`);
  }
  static rows(message: string): MetadatamodelError {
    return new MetadatamodelError("Rows", `rows: ${message}`);
  }
}
