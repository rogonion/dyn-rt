// The js-eval-kernel kernel adapters for the jupyter-server (ADR 0022/0024):
//
// - `default.ts` — [`DefaultJsEvalKernel`], the default [`JsEvalKernel`]
//   adapter (the leaf kernel over a `ScriptEvaluator`).
// - [`JsEvalKernelProvisioner`] — a `KernelProvisioner` launching
//   `DefaultJsEvalKernel` leaves under the `js-eval` kernelspec. Plus
//   [`registerOn`] to register the spec on an md-uri-router-kernel
//   provisioner — its `uri_patterns` / `formats` metadata seeds the router's
//   `UriKernelRegistry`, so the `dynrt` router kernel routes
//   `dynrt://js-eval/**` js-fence directives here AND sessions can bind
//   `js-eval` directly.
//
// TS adaptation: `registerOn` takes the router provisioner STRUCTURALLY
// (just its `registerKernel` method), so @dyn-rt/md-uri-router-kernel stays a
// dev/test-only concern and is not a hard dependency of this package.

import type { EntityMap } from "@dyn-rt/jupyter-protocol";
import type { KernelBackend, KernelProvisioner, KernelSpec } from "@dyn-rt/jupyter-server";
import { ServerError } from "@dyn-rt/jupyter-server";

import type { ScriptEvaluator } from "../../domain/kernel.ts";
import { KERNEL_AUTHORITY, SPEC_FORMATS } from "../../domain/eval.ts";
import { DefaultJsEvalKernel } from "./default.ts";

export * from "./default.ts";

/** The kernelspec name the js-eval kernel answers to. */
export const JS_EVAL_SPEC_NAME = "js-eval";

/**
 * The uri pattern under which all of this kernel's op directives live
 * (`dynrt://js-eval/**` — the run op).
 */
export const JS_EVAL_URI_PATTERN = "dynrt://js-eval/**";

/** Launches `DefaultJsEvalKernel`s sharing `evaluator`. */
export class JsEvalKernelProvisioner implements KernelProvisioner {
  private readonly evaluatorValue: ScriptEvaluator | undefined;

  constructor(evaluator?: ScriptEvaluator) {
    this.evaluatorValue = evaluator;
  }

  static new(evaluator?: ScriptEvaluator): JsEvalKernelProvisioner {
    return new JsEvalKernelProvisioner(evaluator);
  }

  /** The shared evaluator (undefined -> each launch gets the plain-eval default). */
  evaluator(): ScriptEvaluator | undefined {
    return this.evaluatorValue;
  }

  /**
   * The kernelspec this provisioner serves; its metadata declares the
   * `uri_patterns` + `formats` the router registry seeds from.
   */
  static spec(): KernelSpec {
    return {
      name: JS_EVAL_SPEC_NAME,
      displayName: "JavaScript eval (dyn-rt)",
      language: "typescript",
      metadata: {
        uri_patterns: [JS_EVAL_URI_PATTERN],
        formats: [...SPEC_FORMATS],
        authority: KERNEL_AUTHORITY,
      },
    };
  }

  listSpecs(): KernelSpec[] {
    return [JsEvalKernelProvisioner.spec()];
  }

  async launch(kernelName: string, _notebookMetadata?: EntityMap): Promise<KernelBackend> {
    if (kernelName !== JS_EVAL_SPEC_NAME) {
      throw ServerError.unknownKernel(kernelName);
    }
    return DefaultJsEvalKernel.new(this.evaluatorValue);
  }
}

/** The structural slice of an md-uri-router-kernel provisioner that `registerOn` needs. */
export interface RouterProvisioner {
  registerKernel(spec: KernelSpec, factory: () => KernelBackend): void;
}

/**
 * Registers the `js-eval` spec on an md-uri-router-kernel provisioner, so the
 * `dynrt` router kernel can route to it (the spec's `uri_patterns` / `formats`
 * seed the shared router registry) and sessions can bind `js-eval` directly.
 */
export function registerOn(router: RouterProvisioner, evaluator?: ScriptEvaluator): void {
  router.registerKernel(JsEvalKernelProvisioner.spec(), () => DefaultJsEvalKernel.new(evaluator));
}
