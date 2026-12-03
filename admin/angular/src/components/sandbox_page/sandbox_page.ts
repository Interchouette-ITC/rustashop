import { Component } from "@angular/core";

import {
  template as sandboxPageTpl,
  styles as sandboxPageStyles,
} from "@generated/sandbox_page.ng";

@Component({
  selector: "rs-sandbox-page",
  template: sandboxPageTpl,
  styles: sandboxPageStyles,
})
export class SandboxPage {
  protected readonly tagline =
    "Sandbox jobs and audit. Full panel grows with the shared template.";
  protected readonly agentsHref = "/agents";
}
