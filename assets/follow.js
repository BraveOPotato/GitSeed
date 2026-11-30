// "Seed this project" on the local UI: adds the project to seed.toml through the token-protected API.
document.getElementById("f").onclick = async (e) => {
  const token = document.querySelector("meta[name=gs-token]").content;
  const status = document.getElementById("fs");
  const r = await fetch("/api/follow", {
    method: "POST",
    headers: { "x-gitseed-token": token, "content-type": "text/plain" },
    body: e.target.dataset.a,
  });
  if (r.ok) {
    e.target.textContent = "Seeding";
    status.textContent = "Added. The seeder picks it up on its next pass.";
  } else {
    status.textContent = "Not added: " + (await r.text());
  }
};
