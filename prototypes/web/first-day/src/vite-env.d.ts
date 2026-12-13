/// <reference types="vite/client" />

declare module '*.glb?url&no-inline' {
  const url: string;
  export default url;
}
