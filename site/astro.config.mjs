import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';

// GitHub Pages project site. Change both if you deploy elsewhere.
export default defineConfig({
  site: 'https://braveopotato.github.io',
  base: '/GitSeed',
  trailingSlash: 'always',
  integrations: [
    starlight({
      title: 'gitseed',
      description: 'Git hosting that cannot be taken down: repositories as ordinary BitTorrent files and a signed manifest, found through the Mainline DHT.',
      favicon: '/favicon.svg',
      customCss: ['./src/styles/guide.css'],
      social: [{ icon: 'github', label: 'GitHub', href: 'https://github.com/BraveOPotato/GitSeed' }],
      editLink: { baseUrl: 'https://github.com/BraveOPotato/GitSeed/edit/main/site/' },
      lastUpdated: true,
      head: [
        { tag: 'link', attrs: { rel: 'preconnect', href: 'https://fonts.googleapis.com' } },
        { tag: 'link', attrs: { rel: 'preconnect', href: 'https://fonts.gstatic.com', crossorigin: '' } },
        { tag: 'link', attrs: { rel: 'stylesheet', href: 'https://fonts.googleapis.com/css2?family=Bodoni+Moda:opsz,wght@6..96,500&family=Jost:wght@400;500&display=swap' } },
        { tag: 'meta', attrs: { property: 'og:image', content: 'https://braveopotato.github.io/GitSeed/assets/dandelion-closeup.jpg' } },
      ],
      sidebar: [
        { label: 'Start here', items: [{ autogenerate: { directory: 'guide/start' } }] },
        { label: 'Publish', items: [{ autogenerate: { directory: 'guide/publish' } }] },
        { label: 'Verify', items: [{ autogenerate: { directory: 'guide/verify' } }] },
        { label: 'Seed and mirror', items: [{ autogenerate: { directory: 'guide/seed' } }] },
        { label: 'Reference', items: [{ autogenerate: { directory: 'guide/reference' } }] },
      ],
    }),
  ],
});
