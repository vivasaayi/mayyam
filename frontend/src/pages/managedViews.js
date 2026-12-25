// Each route reads approved inventory snapshots only. The gateway still enforces API access.
export const managedViews = {
  '': 'Dashboard',
  linux: 'Linux host',
  postgres: 'PostgreSQL host',
  'cloud-resources': 'Cloud resources',
  'data-pillars': 'AWS data pillars',
  databases: 'Database connections',
  diagnostics: 'Diagnostic workbench',
  'query-fingerprints': 'Query intelligence',
  'ai-analysis': 'AI investigations',
};

export const isDiagnostic = view => ['diagnostics', 'query-fingerprints', 'ai-analysis'].includes(view);

export const canReviewData = user => Array.isArray(user?.roles) && user.roles.includes('admin');
