// Shared test fixtures for dyn-rt TypeScript suites (dev-only, like the
// harness): test shapes mirroring go-json's object/misc_test.go. Lives here
// so 2+ modules' test suites can share them — e.g. manipulation and
// metadatamodel reuse the same User/Address/... shapes the go object tests
// use. Port of libs/rust/test-support/src/fixtures.rs; in TS the reflected
// shapes are plain classes (class instances reflect by prototype, field
// names as declared).

export class User {
  ID = 0;
  Name = "";
  Email = "";
}

export class Product {
  ID = 0;
  Name = "";
  Price = 0;
}

export class Address {
  Street = "";
  City = "";
  ZipCode: string | undefined;
}

export class UserProfile {
  Name = "";
  Age = 0;
  Address = new Address();
}

export class UserProfile2 {
  Name = "";
  Age = 0;
  Country = "";
  Occupation = "";
}

export class Employee {
  ID = 0;
  Profile = new UserProfile();
  Skills: string[] = [];
  ProjectHours: Record<string, number> = {};
}

export class Company {
  Name = "";
  Employees: User[] = [];
}

export class NestedItem {
  ID = 0;
  MapData: Record<string, string> = {};
  ListData: string[] = [];
}

export class Circle {
  Radius = 0;
}

export class Square {
  Side = 0;
}

/** go's `Shape` interface as a TS union (port of the Rust `ShapeEnum`). */
export type ShapeEnum = { tag: "Circle"; value: Circle } | { tag: "Square"; value: Square };

export class UserWithAddress {
  Name = "";
  Address: Address | undefined;
}

/** go's anonymous `struct { Name string; Value int }` items of ComplexData. */
export class ComplexDataItem {
  Name = "";
  Value = 0;
}

/** go's ComplexData: highly nested struct with maps, slices and a struct. */
export class ComplexData {
  ID = 0;
  Details: Record<string, string> = {};
  Items: ComplexDataItem[] = [];
  User = new User();
}

// ---------------------------------------------------------------------------
// sample values
// ---------------------------------------------------------------------------

export function sampleUser(): User {
  const user = new User();
  user.ID = 1;
  user.Name = "amy";
  user.Email = "amy@example.com";
  return user;
}

export function sampleAddress(): Address {
  const address = new Address();
  address.Street = "1 Main St";
  address.City = "Springfield";
  address.ZipCode = "12345";
  return address;
}

export function sampleUserProfile(): UserProfile {
  const profile = new UserProfile();
  profile.Name = "amy";
  profile.Age = 30;
  profile.Address = sampleAddress();
  return profile;
}

export function sampleProduct(): Product {
  const product = new Product();
  product.ID = 7;
  product.Name = "widget";
  product.Price = 9.99;
  return product;
}

export function sampleEmployee(): Employee {
  const employee = new Employee();
  employee.ID = 3;
  employee.Profile = sampleUserProfile();
  employee.Skills = ["rust", "go"];
  employee.ProjectHours = { core: 40 };
  return employee;
}

export function sampleCompany(): Company {
  const company = new Company();
  company.Name = "acme";
  company.Employees = [sampleUser()];
  return company;
}

export function sampleNestedItem(): NestedItem {
  const item = new NestedItem();
  item.ID = 1;
  item.MapData = { k: "v" };
  item.ListData = ["1", "x"];
  return item;
}
