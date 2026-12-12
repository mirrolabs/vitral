// SPDX-License-Identifier: CC-BY-4.0
import type { DevCopy } from './types';

const ko: DevCopy = {
  licensing: {
    free: 'AGPL-3.0 라이선스의 무료 오픈소스.',
    commercial: '상용 라이선스:',
  },
  dev: {
    kicker: '개발자와 AI 에이전트를 위해',
    title: '브라우저를 위한 저지연 원격 디스플레이.',
    dim: 'Rust로 작성되었습니다.',
    lead: '앱과 AI 에이전트를 만들 수 있는 공개 crate와 프로토콜.',
    items: [
      { title: 'WebAssembly 수신기', desc: '브라우저에서 실행되는 Rust로, WebSocket 또는 WebTransport로 canvas에 그립니다.' },
      { title: '픽셀 단위로 정확한 텍스트', desc: '무손실로 전송되어 사람과 비전 모델 모두 읽을 수 있습니다.' },
      { title: '바뀐 부분만', desc: '바뀐 영역만 보내고, 움직이는 곳에만 동영상을 씁니다.' },
      { title: '입력', desc: '포인터, 키, 스크롤, 터치가 컴퓨터로 돌아갑니다.' },
      { title: '공개 프로토콜', desc: 'spec/protocol-v0.md, CC-BY-4.0.' },
      { title: '임베드 가능한 crate', desc: 'vitral-engine, vitral-proto, vitral-receiver-core, vitral-web.' },
    ],
    docs: '문서',
  },
};

export default ko;
