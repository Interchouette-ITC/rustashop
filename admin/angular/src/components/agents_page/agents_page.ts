import { Component } from "@angular/core";

import {
  template as agentsPageTpl,
  styles as agentsPageStyles,
} from "@generated/agents_page.ng";

@Component({
  selector: "rs-agents-page",
  template: agentsPageTpl,
  styles: agentsPageStyles,
})
export class AgentsPage {
  protected readonly tagline =
    "Operator AI tools and providers. Full panel grows with the shared template.";
  protected readonly sandboxHref = "/sandbox";
}
