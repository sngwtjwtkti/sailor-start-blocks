import { createFileRoute } from '@tanstack/react-router';

export const Route=createFileRoute('/Privacy')({
  head:()=>({meta:[{title:'Privacy Policy — Sailor'},{name:'description',content:'Read Sailor’s privacy policy.'},{property:'og:title',content:'Privacy Policy — Sailor'},{property:'og:description',content:'Read Sailor’s privacy policy.'},{property:'og:type',content:'website'},{name:'twitter:card',content:'summary_large_image'}]}),
  server:{handlers:{GET:async()=>{const {serveLegalPage}=await import('@/lib/legal-documents.server');return serveLegalPage('privacy')}}},
});