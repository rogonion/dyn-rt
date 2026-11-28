//! Shared test fixtures for dyn-rt suites: test types mirroring go-json's
//! object/misc_test.go shapes. Lives here (dev-only, like the harness) so 2+
//! modules' test suites can share them — e.g. dyn-rt-manipulation and
//! dyn-rt-metadatamodel (the manipulation suites reuse the same
//! User/Address/... shapes the go object tests use).

#![allow(dead_code, unused_macros, unused_imports)]

use std::collections::HashMap;

use dyn_rt_reflect::{Reflect, ReflectEnum, ReflectStruct};
use dyn_rt_shared::Value;

// ---------------------------------------------------------------------------
// test types (mirrors misc_test.go)
// ---------------------------------------------------------------------------

#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
#[reflect(new)]
pub struct User {
    #[reflect(rename = "ID")]
    pub id: i64,
    #[reflect(rename = "Name")]
    pub name: String,
    #[reflect(rename = "Email")]
    pub email: String,
}

#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
#[reflect(new)]
pub struct Product {
    #[reflect(rename = "ID")]
    pub id: i64,
    #[reflect(rename = "Name")]
    pub name: String,
    #[reflect(rename = "Price")]
    pub price: f64,
}

#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
#[reflect(new)]
pub struct Address {
    #[reflect(rename = "Street")]
    pub street: String,
    #[reflect(rename = "City")]
    pub city: String,
    #[reflect(rename = "ZipCode")]
    pub zip_code: Option<String>,
}

#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
#[reflect(new)]
pub struct UserProfile {
    #[reflect(rename = "Name")]
    pub name: String,
    #[reflect(rename = "Age")]
    pub age: i64,
    #[reflect(rename = "Address")]
    pub address: Address,
}

#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
#[reflect(new)]
pub struct UserProfile2 {
    #[reflect(rename = "Name")]
    pub name: String,
    #[reflect(rename = "Age")]
    pub age: i64,
    #[reflect(rename = "Country")]
    pub country: String,
    #[reflect(rename = "Occupation")]
    pub occupation: String,
}

#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
#[reflect(new)]
pub struct Employee {
    #[reflect(rename = "ID")]
    pub id: i64,
    #[reflect(rename = "Profile")]
    pub profile: UserProfile,
    #[reflect(rename = "Skills")]
    pub skills: Vec<String>,
    #[reflect(rename = "ProjectHours")]
    pub project_hours: HashMap<String, i64>,
}

#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
#[reflect(new)]
pub struct Company {
    #[reflect(rename = "Name")]
    pub name: String,
    #[reflect(rename = "Employees")]
    // Box<User> mirrors go's []*User (indirection inside a sequence)
    #[allow(clippy::vec_box)]
    pub employees: Vec<Box<User>>,
}

#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
#[reflect(new)]
pub struct NestedItem {
    #[reflect(rename = "ID")]
    pub id: i64,
    #[reflect(rename = "MapData")]
    pub map_data: HashMap<String, Value>,
    #[reflect(rename = "ListData")]
    pub list_data: Vec<Value>,
}

#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
#[reflect(new)]
pub struct Circle {
    #[reflect(rename = "Radius")]
    pub radius: f64,
}

#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
#[reflect(new)]
pub struct Square {
    #[reflect(rename = "Side")]
    pub side: f64,
}

#[derive(ReflectEnum, Clone, Debug, PartialEq)]
pub enum ShapeEnum {
    Circle(Circle),
    Square(Square),
}

/// go's `Shape` interface as a Rust trait: every shape implements it. With
/// `Reflect` as a supertrait, `Box<dyn Shape>` / `&dyn Shape` upcast to
/// `Box<dyn Reflect>` / `&dyn Reflect` (trait upcasting), so a conversion
/// target can be written against `dyn Shape` and still participate in
/// reflection.
pub trait Shape: dyn_rt_reflect::Reflect {
    fn is_shape(&self) -> bool;
}

impl Shape for Circle {
    fn is_shape(&self) -> bool {
        true
    }
}

impl Shape for Square {
    fn is_shape(&self) -> bool {
        true
    }
}

#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
#[reflect(new)]
pub struct UserWithAddress {
    #[reflect(rename = "Name")]
    pub name: String,
    #[reflect(rename = "Address")]
    pub address: Box<Address>,
}

// ---------------------------------------------------------------------------
// sample values
// ---------------------------------------------------------------------------

pub fn sample_user() -> User {
    User {
        id: 1,
        name: "amy".to_string(),
        email: "amy@example.com".to_string(),
    }
}

pub fn sample_address() -> Address {
    Address {
        street: "1 Main St".to_string(),
        city: "Springfield".to_string(),
        zip_code: Some("12345".to_string()),
    }
}

pub fn sample_user_profile() -> UserProfile {
    UserProfile {
        name: "amy".to_string(),
        age: 30,
        address: sample_address(),
    }
}

pub fn sample_product() -> Product {
    Product {
        id: 7,
        name: "widget".to_string(),
        price: 9.99,
    }
}

pub fn sample_employee() -> Employee {
    Employee {
        id: 3,
        profile: sample_user_profile(),
        skills: vec!["rust".to_string(), "go".to_string()],
        project_hours: HashMap::from([("core".to_string(), 40i64)]),
    }
}

pub fn sample_company() -> Company {
    Company {
        name: "acme".to_string(),
        employees: vec![Box::new(sample_user())],
    }
}

pub fn sample_nested_item() -> NestedItem {
    NestedItem {
        id: 1,
        map_data: HashMap::from([("k".to_string(), Value::from("v"))]),
        list_data: vec![Value::from(1i64), Value::from("x")],
    }
}

// ---------------------------------------------------------------------------
// object-package fixtures (mirror object/misc_test.go)
// ---------------------------------------------------------------------------

/// go's anonymous `struct { Name string; Value int }` items of ComplexData.
#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
#[reflect(new)]
pub struct ComplexDataItem {
    #[reflect(rename = "Name")]
    pub name: String,
    #[reflect(rename = "Value")]
    pub value: i64,
}

/// go's ComplexData: highly nested struct with maps, slices and a struct.
#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
#[reflect(new)]
pub struct ComplexData {
    #[reflect(rename = "ID")]
    pub id: i64,
    #[reflect(rename = "Details")]
    pub details: HashMap<String, Value>,
    #[reflect(rename = "Items")]
    pub items: Vec<ComplexDataItem>,
    #[reflect(rename = "User")]
    pub user: User,
}
