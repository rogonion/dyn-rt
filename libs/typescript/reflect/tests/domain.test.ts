// Data-driven suite for the reflect domain (ADR 0004/0009):
// tests src/domain.ts — kindOf, isPlainObject, className, reflectRef,
// reflectTypeName, typeKeyOf, typeIdentityOf, typeInfoOf.

import { test } from "vitest";
import { TestReport, newTestTitle, fixtures } from "@dyn-rt/test-support";
import { className, isClassInstance, isPlainObject, jsonTypeName, kindOf, reflectRef, reflectTypeName, typeIdentityOf, typeInfoOf, typeKeyOf } from "../src/index.js";

interface DomainCase {
  testTitle?: string;
  run: () => unknown;
  expected: unknown;
}

const domainCases: DomainCase[] = [
  {
    testTitle: "kindOf discriminates primitives",
    run: () => [kindOf(null), kindOf(undefined), kindOf(true), kindOf(1), kindOf(1n), kindOf("s"), kindOf(Symbol("x"))].join(","),
    expected: "null,undefined,boolean,number,bigint,string,symbol",
  },
  {
    testTitle: "kindOf discriminates object shapes",
    run: () => [kindOf([]), kindOf({}), kindOf(new Date()), kindOf(new fixtures.User()), kindOf(new Map()), kindOf(() => 1)].join(","),
    expected: "array,plain-object,date,class-instance,class-instance,function",
  },
  {
    testTitle: "isPlainObject only for Object.prototype/null proto",
    run: () => [isPlainObject({}), isPlainObject(Object.create(null)), isPlainObject([]), isPlainObject(new fixtures.User())].join(","),
    expected: "true,true,false,false",
  },
  { testTitle: "isClassInstance for user classes", run: () => [isClassInstance(new fixtures.User()), isClassInstance({}), isClassInstance(new Number(5))].join(","), expected: "true,false,true" },
  { testTitle: "className reads the constructor name", run: () => [className(new fixtures.User()), className(new Number(5))].join(","), expected: "User,Number" },
  { testTitle: "reflectRef routes arrays to Sequence", run: () => reflectRef([1, 2]), expected: "Sequence" },
  { testTitle: "reflectRef routes plain objects to Map", run: () => reflectRef({ a: 1 }), expected: "Map" },
  { testTitle: "reflectRef routes class instances to Class", run: () => reflectRef(new fixtures.User()), expected: "Class" },
  {
    testTitle: "reflectRef routes boxed primitives to Scalar",
    run: () => [reflectRef(new Number(5)), reflectRef(new String("x")), reflectRef(new Boolean(true))].join(","),
    expected: "Scalar,Scalar,Scalar",
  },
  {
    testTitle: "reflectRef routes scalars to Scalar",
    run: () => [reflectRef(null), reflectRef(undefined), reflectRef(1), reflectRef("s"), reflectRef(true)].join(","),
    expected: "Scalar,Scalar,Scalar,Scalar,Scalar",
  },
  { testTitle: "reflectRef routes Date/Map/RegExp to Unknown", run: () => [reflectRef(new Date()), reflectRef(new Map()), reflectRef(/x/)].join(","), expected: "Unknown,Unknown,Unknown" },
  {
    testTitle: "reflectTypeName is the kind or class name",
    run: () => [reflectTypeName(1), reflectTypeName("s"), reflectTypeName([1]), reflectTypeName({}), reflectTypeName(new fixtures.Product()), reflectTypeName(new Date())].join(","),
    expected: "number,string,array,plain-object,Product,date",
  },
  {
    testTitle: "typeKeyOf: scalars by kind, containers lowercased, classes by name",
    run: () => [typeKeyOf(1), typeKeyOf("s"), typeKeyOf(null), typeKeyOf([1]), typeKeyOf({}), typeKeyOf(new fixtures.User()), typeKeyOf(new Date())].join(","),
    expected: "number,string,null,sequence,map,User,unknown",
  },
  {
    testTitle: "typeIdentityOf is the constructor for objects, undefined for primitives",
    run: () => [typeIdentityOf(new fixtures.User()) === fixtures.User, typeIdentityOf({}) === Object, typeIdentityOf(1) === undefined].join(","),
    expected: "true,true,true",
  },
  {
    testTitle: "jsonTypeName names JSON shapes",
    run: () => [jsonTypeName(null), jsonTypeName(true), jsonTypeName(1), jsonTypeName("s"), jsonTypeName([]), jsonTypeName({})].join(","),
    expected: "null,boolean,number,string,array,object",
  },
  {
    testTitle: "typeInfoOf bundles name, identity, kind",
    run: () => {
      const info = typeInfoOf(new fixtures.User());
      return [info.typeName, info.kind, info.identity === fixtures.User].join(",");
    },
    expected: "User,Class,true",
  },
];

test("domain cases (src/domain.ts)", () => {
  const report = new TestReport("domain_cases", "reflect domain routing + type names (src/domain.ts)");
  for (const testCase of domainCases) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
