export type AdminAuthProof = NonNullable<
  Window["__DEBRIX_ADMIN_AUTH_PROOF__"]
>;

export function peekAdminAuthProof(): AdminAuthProof | null {
  const proof = window.__DEBRIX_ADMIN_AUTH_PROOF__;
  if (
    !proof ||
    !["SIGN_IN", "PASSWORD_RECOVERY", "ADMIN_INVITE"].includes(proof.flow) ||
    !["TOKEN_HASH", "PROVIDER_PROOF"].includes(proof.kind) ||
    proof.value.length < 32 ||
    proof.value.length > 4096
  ) {
    return null;
  }
  return proof;
}

export function authProofCaptureFailed(): boolean {
  return window.__DEBRIX_ADMIN_AUTH_PROOF_ERROR__ === true;
}

export function clearAdminAuthProof(): void {
  delete window.__DEBRIX_ADMIN_AUTH_PROOF__;
  delete window.__DEBRIX_ADMIN_AUTH_PROOF_ERROR__;
}
