import { createRouter, createWebHashHistory } from 'vue-router'

const routes = [
  { path: '/', name: 'discover', component: () => import('./pages/DiscoverPage.vue'), meta: { title: '发现' } },
  { path: '/search', name: 'search', component: () => import('./pages/SearchPage.vue'), meta: { title: '搜索' } },
  { path: '/site/:key', name: 'site', component: () => import('./pages/SitePage.vue'), meta: { title: '站点' } },
  { path: '/work/:source/:id', name: 'work', component: () => import('./pages/WorkPage.vue'), meta: { title: '作品' } },
  {
    path: '/read/comic/:source/:work/:chapter',
    name: 'comic-reader',
    component: () => import('./pages/ComicReaderPage.vue'),
    meta: { immersive: true, title: '阅读' },
  },
  {
    path: '/read/novel/:source/:work/:chapter',
    name: 'novel-reader',
    component: () => import('./pages/NovelReaderPage.vue'),
    meta: { immersive: true, title: '阅读' },
  },
  {
    path: '/play/:source/:work/:chapter',
    name: 'video-player',
    component: () => import('./pages/VideoPlayerPage.vue'),
    meta: { immersive: true, title: '播放' },
  },
  { path: '/library', name: 'library', component: () => import('./pages/LibraryPage.vue'), meta: { title: '收藏' } },
  { path: '/history', name: 'history', component: () => import('./pages/HistoryPage.vue'), meta: { title: '历史' } },
  { path: '/downloads', name: 'downloads', component: () => import('./pages/DownloadsPage.vue'), meta: { title: '下载' } },
  { path: '/rankings', name: 'rankings', component: () => import('./pages/RankingsPage.vue'), meta: { title: '排行榜' } },
  { path: '/subscriptions', name: 'subscriptions', component: () => import('./pages/SubscriptionsPage.vue'), meta: { title: '订阅' } },
  { path: '/sites', name: 'sites', component: () => import('./pages/SitesPage.vue'), meta: { title: '站点管理' } },
  { path: '/settings', name: 'settings', component: () => import('./pages/SettingsPage.vue'), meta: { title: '设置' } },
  { path: '/:pathMatch(.*)*', redirect: '/' },
]

export const router = createRouter({
  history: createWebHashHistory(),
  routes,
})

export default router
