// @ts-check
const repository = 'https://git.cdot.io/cdot.io/scm-cli-rs';

/** @type {import('@docusaurus/types').Config} */
export default {
  title: 'scm CLI',
  tagline: 'One command line for everything managed through Strata Cloud Manager',

  // Where docs/DESIGN.md section 8 places the site once the repository is public. Nothing is
  // published there yet, and no workflow deploys it.
  url: 'https://cdot65.github.io',
  baseUrl: '/scm-cli-rs/',

  // A broken link, anchor or image fails the build.
  onBrokenLinks: 'throw',
  onBrokenAnchors: 'throw',
  onDuplicateRoutes: 'throw',
  markdown: {
    hooks: {
      onBrokenMarkdownLinks: 'throw',
      onBrokenMarkdownImages: 'throw',
    },
  },

  presets: [
    [
      'classic',
      /** @type {import('@docusaurus/preset-classic').Options} */
      ({
        blog: false,
        docs: {
          routeBasePath: '/',
          sidebarPath: './sidebars.js',
        },
      }),
    ],
  ],

  themeConfig:
    /** @type {import('@docusaurus/preset-classic').ThemeConfig} */
    ({
      announcementBar: {
        id: 'under-construction',
        content: 'scm is under construction, and there is no release yet. The domains iam, incidents, subscription, airs, firewalls and sase work, and so does dlp. browser can only read so far.',
        isCloseable: false,
      },
      navbar: {
        title: 'scm CLI',
        items: [{ href: repository, label: 'Repository', position: 'right' }],
      },
    }),
};
