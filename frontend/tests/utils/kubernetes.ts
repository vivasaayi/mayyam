import { createServer } from 'node:http';
import { once } from 'node:events';
import { randomUUID } from 'node:crypto';
import { test as authenticated, expect } from './session';

// Only the external Kubernetes API is simulated. The Mayyam server registers
// the clusters, authenticates requests and translates Kubernetes resources.
function kubeList(path: string, cluster: string) {
  const names = ['orders', 'billing'];
  if (path === '/api/v1/namespaces') {
    return { apiVersion: 'v1', kind: 'NamespaceList', metadata: {},
      items: names.map(name => ({ metadata: { name }, status: { phase: 'Active' } })) };
  }
  const match = path.match(/^\/(?:apis\/apps\/v1|api\/v1)(?:\/namespaces\/([^/]+))?\/(deployments|pods)$/);
  if (!match) return;
  const pods = match[2] === 'pods';
  const items = names.filter(ns => !match[1] || ns === match[1]).map(namespace => {
    const name = cluster + '-' + namespace;
    const labels = { app: name };
    const podSpec = { containers: [{ name: 'app', image: 'example/app:1' }] };
    return {
      metadata: { name: pods ? name + '-pod' : name, namespace, labels },
      spec: pods ? podSpec : { replicas: 1, selector: { matchLabels: labels },
        template: { metadata: { labels }, spec: podSpec } },
      status: pods ? { phase: 'Running' } : { replicas: 1, readyReplicas: 1, availableReplicas: 1 },
    };
  });
  return { apiVersion: pods ? 'v1' : 'apps/v1', kind: pods ? 'PodList' : 'DeploymentList', metadata: {}, items };
}

export const test = authenticated.extend<{}, { clusters: string[] }>({
  clusters: [async ({ session }, use) => {
    const host = process.env.KUBE_FIXTURE_HOST || '127.0.0.1';
    const headers = session.token ? { Authorization: 'Bearer ' + session.token } : {};
    const ids: string[] = [];
    const servers: ReturnType<typeof createServer>[] = [];
    try {
      for (const cluster of ['east', 'west']) {
        const server = createServer((req, res) => {
          const list = kubeList(req.url!.split('?')[0], cluster);
          res.writeHead(list ? 200 : 404, { 'Content-Type': 'application/json' });
          res.end(JSON.stringify(list || { message: 'Unknown fixture endpoint' }));
        });
        servers.push(server);
        server.listen(0, host);
        await once(server, 'listening');
        const address = server.address();
        if (!address || typeof address === 'string') throw Error('Missing fixture port');
        const created = await session.api.post('/api/kubernetes-clusters', {
          headers, data: {
            name: 'e2e-' + cluster + '-' + randomUUID(),
            api_server_url: 'http://' + host + ':' + address.port,
          },
        });
        await expect(created).toBeOK();
        ids.push((await created.json()).id);
      }
      await use(ids);
    } finally {
      for (const server of servers) server.close();
      const results = await Promise.all(ids.map(id =>
        session.api.delete('/api/kubernetes-clusters/' + id, { headers })));
      for (const result of results) await expect(result).toBeOK();
    }
  }, { scope: 'worker' }],
});

export { expect };
