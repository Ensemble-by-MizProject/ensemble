import { Icon } from "../ui/Icon";

export function isLocalHost(host: string) {
  return host === "localhost" || host === "127.0.0.1";
}

export function LocalServiceWarning({ hosts }: { hosts: string[] }) {
  if (!hosts.some(isLocalHost)) return null;
  return (
    <div className="security-review-inline-warn" role="note">
      <Icon name="warning" size={18} />
      <span>
        <strong>Check the local service.</strong> Approving localhost or 127.0.0.1 lets this plugin
        use HTTP on any port of that host. Find the port in the plugin source and check which
        program listens there. It could act as a proxy and forward your writing elsewhere. Leave access off
        unless you trust both the plugin and the program.
      </span>
    </div>
  );
}
