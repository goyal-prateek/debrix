(() => {
  const preference = localStorage.getItem("debrix.admin.theme") || "system";
  const dark =
    preference === "dark" ||
    (preference === "system" &&
      matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.dataset.theme = "debrix";
  document.documentElement.dataset.colorScheme = dark ? "dark" : "light";
})();
