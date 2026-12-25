export function Devices({online}:{online:boolean}) {
return <svg className="devices" viewBox="0 0 350 174" aria-hidden>
<defs>
 <linearGradient id="rim" x2=".25" y2="1"><stop stopColor="#fff"/><stop offset=".6" stopColor="#C6D8F5"/><stop offset="1" stopColor="#8CA4C4"/></linearGradient>
 <linearGradient id="foot" x2=".6" y2="1"><stop stopColor="#697EAA"/><stop offset=".6" stopColor="#CEDFFA"/><stop offset="1" stopColor="#fff"/></linearGradient>
 <linearGradient id="sky" x1="0" y1="1" x2=".95" y2=".2"><stop stopColor="#1261F4"/><stop offset=".51" stopColor="#448DFF"/><stop offset="1" stopColor="#A2E2FF"/></linearGradient>
 <linearGradient id="ray" x2=".8" y2=".8"><stop stopColor="#D5F6FF"/><stop offset="1" stopColor="#B3EEFF" stopOpacity=".08"/></linearGradient>
 <radialGradient id="shade"><stop stopColor="#224B9B" stopOpacity=".29"/><stop offset="1" stopColor="#4489FB" stopOpacity="0"/></radialGradient>
 <clipPath id="monitor"><rect width="139" height="88" rx="7"/></clipPath>
 <clipPath id="phone"><rect width="51" height="101" rx="9"/></clipPath>
</defs>
<ellipse cx="244" cy="149" rx="104" ry="16" fill="url(#shade)"/>
<ellipse cx="64" cy="156" rx="56" ry="11" fill="url(#shade)"/>
<path d="M87 106 C139 151 166 104 202 104" fill="none" stroke={online?"#1AAA86":"#4588F6"} strokeWidth="3.5" strokeLinecap="round" strokeDasharray="1 9"/>
<g transform="translate(175,18) skewY(6)">
 <path d="M54 87h31l3 22 19 6v4H34v-4l17-6Z" fill="url(#foot)" stroke="#9FB9E6"/>
 <path d="M35 115h71" stroke="white" strokeWidth="2"/>
 <rect x="-4" y="-7" width="154" height="103" rx="12" fill="url(#rim)" stroke="#9DB5DE"/>
 <rect x="-7" y="-6" width="152" height="102" rx="11" fill="url(#rim)" stroke="white" strokeWidth="2"/>
 <g clipPath="url(#monitor)">
 <path fill="url(#sky)" d="M0 0h139v89H0z"/>
 <path fill="url(#ray)" d="M-20 118C25 65 54 75 86 23Q103-3 154-3L151 99Z"/>
 <path fill="#1658F3" opacity=".45" d="M-5 90C50 83 106 80 144 3V98H0Z"/>
 <path fill="#1140D2" opacity=".52" d="M30 95Q143 72 150 48V95Z"/>
 <g transform="translate(50 24)" fill="white"><path d="M0 10 19 0 38 10 19 20Z" opacity=".82"/><path d="M0 13 17 23V43L0 33Z"/><path d="M38 13 21 23V43L38 33Z" opacity=".63"/><path d="M4 22l4 5-4 2m6 2 4 2" stroke="#3275EC" fill="none" strokeWidth="2" strokeLinecap="round"/></g>
 </g></g>
<g transform="translate(40 52) skewY(-9)">
 <rect x="-7" y="-5" width="62" height="112" rx="13" fill="url(#rim)" stroke="#8CA3CA"/>
 <rect x="-4" y="-4" width="59" height="109" rx="13" fill="url(#rim)" stroke="white" strokeWidth="1.8"/>
 <g clipPath="url(#phone)">
 <path d="M0 0h51v101H0Z" fill="url(#sky)"/>
 <path d="M-7 94Q12 73 15 53T59 2V104H0Z" fill="url(#ray)"/>
 <path d="M-7 110C3 59 57 95 57 8L55 108Z" fill="#0E52EC" opacity=".56"/>
 <rect x="17" y="4" width="17" height="4" rx="2" fill="#1846A3"/>
 <path d="M17 96h17" stroke="white" strokeWidth="2" strokeLinecap="round"/>
 </g></g>
<g transform="translate(131 86)">
 <circle r="20" fill="white" opacity=".95"/><circle r="19" fill="none" stroke="#fff" strokeWidth="2"/>
 <g fill="none" stroke={online?"#159B79":"#327AF8"} strokeWidth="2.6" strokeLinecap="round">
 {online?<path d="M-8 0l6 6L9-6"/>:<path d="M-10-4Q0-13 10-4M-6 1Q0-5 6 1M-2 5Q0 3 2 5M0 9h0"/>}
 </g>
</g>
</svg>
}
