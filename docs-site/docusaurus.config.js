// @ts-check
const repository = 'https://git.cdot.io/cdot.io/scm-cli-rs';

/** @type {import('@docusaurus/types').Config} */
export default {
  title: 'scm CLI',
  tagline: 'One command line for everything managed through Strata Cloud Manager',

  // Where docs/DESIGN.md section 8 places the site with the first public release. Nothing is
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
        id: 'early-preview',
        content:
          'scm is an early preview, and no product of Palo Alto Networks. Begin with a test tenant.',
        isCloseable: false,
      },
      navbar: {
        title: 'scm CLI',
        items: [{ href: repository, label: 'Repository', position: 'right' }],
      },
    }),
};
