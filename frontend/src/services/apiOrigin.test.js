import { apiOrigin } from './apiOrigin';

test('deployment follows the browser origin unless an API URL is configured', () => {
  expect(apiOrigin('', 'https://example.test:20180')).toBe('https://example.test:20180');
  expect(apiOrigin('http://127.0.0.1:43210', 'https://example.test')).toBe('http://127.0.0.1:43210');
});
