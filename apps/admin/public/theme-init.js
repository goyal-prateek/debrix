(() => {
  if (window.location.pathname === "/auth/confirm" && window.location.hash) {
    const params = new URLSearchParams(window.location.hash.slice(1));
    const providerProof = params.get("access_token");
    const tokenHash = params.get("token_hash");
    const providerType = params.get("type");
    const requestedFlow = params.get("flow");
    const flow =
      requestedFlow === "PASSWORD_RECOVERY" || providerType === "recovery"
        ? "PASSWORD_RECOVERY"
        : requestedFlow === "ADMIN_INVITE" || providerType === "invite"
          ? "ADMIN_INVITE"
          : requestedFlow === "SIGN_IN" ||
              providerType === "magiclink" ||
              providerType === "email"
            ? "SIGN_IN"
            : null;

    if (flow && (providerProof || tokenHash)) {
      window.__DEBRIX_ADMIN_AUTH_PROOF__ = {
        flow,
        kind: tokenHash ? "TOKEN_HASH" : "PROVIDER_PROOF",
        value: tokenHash || providerProof,
      };
    } else {
      window.__DEBRIX_ADMIN_AUTH_PROOF_ERROR__ = true;
    }

    window.history.replaceState(
      null,
      "",
      `${window.location.pathname}${window.location.search}`,
    );
  }

  const storedPreference = localStorage.getItem("debrix.admin.theme");
  const preference =
    storedPreference === "light" || storedPreference === "dark"
      ? storedPreference
      : "system";
  const dark =
    preference === "dark" ||
    (preference === "system" &&
      matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.dataset.theme = "debrix";
  document.documentElement.dataset.colorScheme = dark ? "dark" : "light";
})();
