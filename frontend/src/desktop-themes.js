import valley from './assets/backgrounds/series-01.jpg'
import crows from './assets/backgrounds/series-02.jpg'
import leaf from './assets/backgrounds/series-03.jpg'
import sazabi from './assets/backgrounds/series-04.jpg'
import unicorn from './assets/backgrounds/series-05.jpg'
import freedom from './assets/backgrounds/series-06.jpg'
import duel from './assets/backgrounds/series-07.jpg'
import nika from './assets/backgrounds/series-08.jpg'
import sunny from './assets/backgrounds/series-09.jpg'

export const desktopThemes = [
  { id: 'naruto', label: '火影忍者', accent: '#ffab68', hover: '#ffca91', surface: '#513020', backgrounds: [
    { id: 'valley', label: '终结谷·鸣佐对决', image: valley },
    { id: 'crows', label: '宇智波鼬·鸦群', image: crows },
    { id: 'leaf', label: '木叶村·火影岩', image: leaf },
  ] },
  { id: 'gundam', label: '高达', accent: '#72e4ff', hover: '#adf3ff', surface: '#133b54', backgrounds: [
    { id: 'sazabi', label: 'ν高达对沙扎比', image: sazabi },
    { id: 'unicorn', label: '独角兽·毁灭模式', image: unicorn },
    { id: 'freedom', label: '强袭自由', image: freedom },
  ] },
  { id: 'onepiece', label: '海贼王', accent: '#ffda79', hover: '#ffeaab', surface: '#42402c', backgrounds: [
    { id: 'duel', label: '路飞对决', image: duel },
    { id: 'nika', label: '五档路飞·尼卡', image: nika },
    { id: 'sunny', label: '千阳号·破浪', image: sunny },
  ] },
]
