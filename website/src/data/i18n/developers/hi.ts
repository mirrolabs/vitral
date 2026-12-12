// SPDX-License-Identifier: CC-BY-4.0
import type { DevCopy } from './types';

const hi: DevCopy = {
  licensing: {
    free: 'AGPL-3.0 के तहत मुफ़्त और ओपन सोर्स।',
    commercial: 'कमर्शियल लाइसेंस:',
  },
  dev: {
    kicker: 'डेवलपर्स और AI एजेंट्स के लिए',
    title: 'ब्राउज़र के लिए कम लेटेंसी वाला रिमोट डिस्प्ले।',
    dim: 'Rust में लिखा गया।',
    lead: 'ऐप्स और AI एजेंट्स बनाने के लिए खुले crates और प्रोटोकॉल।',
    items: [
      { title: 'WebAssembly रिसीवर', desc: 'ब्राउज़र में Rust, जो WebSocket या WebTransport से canvas पर बनाता है।' },
      { title: 'पिक्सेल-सटीक टेक्स्ट', desc: 'बिना नुकसान के पहुँचता है, लोग और विज़न मॉडल दोनों पढ़ सकते हैं।' },
      { title: 'सिर्फ़ जो बदले', desc: 'सिर्फ़ बदले हिस्से भेजे जाते हैं; वीडियो सिर्फ़ वहाँ जहाँ कुछ हिलता है।' },
      { title: 'इनपुट', desc: 'पॉइंटर, कीज़, स्क्रॉल और टच कंप्यूटर तक वापस जाते हैं।' },
      { title: 'खुला प्रोटोकॉल', desc: 'spec/protocol-v0.md, CC-BY-4.0 के तहत।' },
      { title: 'एम्बेड करने लायक crates', desc: 'vitral-engine, vitral-proto, vitral-receiver-core, vitral-web.' },
    ],
    docs: 'दस्तावेज़',
  },
};

export default hi;
