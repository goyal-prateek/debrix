/// <reference types="vite/client" />

interface ImportMetaEnv {
  readonly VITE_ADMIN_API_URL?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}

type AdminAuthProof = {
  flow: "SIGN_IN" | "PASSWORD_RECOVERY" | "ADMIN_INVITE";
  kind: "TOKEN_HASH" | "PROVIDER_PROOF";
  value: string;
};

interface Window {
  __DEBRIX_ADMIN_AUTH_PROOF__?: AdminAuthProof;
  __DEBRIX_ADMIN_AUTH_PROOF_ERROR__?: boolean;
}
