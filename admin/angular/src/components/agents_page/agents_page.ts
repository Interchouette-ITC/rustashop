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
    "Operator AI tools, MCP connect, and providers. Shared template with the Serenade admin.";
  protected readonly sandboxHref = "/sandbox";
  protected readonly mcpUrl = "http://127.0.0.1:8090/mcp";
  protected readonly mcpSnippet = `{
  "mcpServers": {
    "rustashop": {
      "url": "http://127.0.0.1:8090/mcp"
    }
  }
}`;
}
