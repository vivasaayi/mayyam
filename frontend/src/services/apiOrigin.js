export const apiOrigin = (configured, origin) => configured || origin;
export default apiOrigin(process.env.REACT_APP_API_URL, window.location.origin);
