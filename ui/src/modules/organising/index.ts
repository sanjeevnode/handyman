import type { UiModule } from '../types';

/** Organising. Its actions appear in Tasks; it adds no screen of its own. */
export const organising: UiModule = {
  id: 'organising',
  name: 'Organising',
  pages: [],
  actions: {
    organiseDownloads: { fields: [], phrase: () => 'sort new files in Downloads into folders by type' },
  },
};
