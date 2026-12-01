// Copy buttons: a button[data-copy] copies the <code> next to it. Works on plain http too, where the
// clipboard API is not available outside secure contexts, and says what happened.
document.addEventListener("click", (e) => {
  const b = e.target.closest("button[data-copy]");
  if (!b) return;
  const text = b.parentElement.querySelector("code").textContent;
  const done = () => {
    const label = b.textContent;
    b.textContent = "Copied";
    setTimeout(() => (b.textContent = label), 1600);
  };
  if (navigator.clipboard && isSecureContext) {
    navigator.clipboard.writeText(text).then(done);
  } else {
    const a = document.createElement("textarea");
    a.value = text;
    document.body.appendChild(a);
    a.select();
    document.execCommand("copy");
    a.remove();
    done();
  }
});
// Menus are <details>: close any open one when the click lands outside it, as a dropdown would.
document.addEventListener("click", (e) => {
  document.querySelectorAll("details.menu[open]").forEach((d) => d.contains(e.target) || d.removeAttribute("open"));
});
