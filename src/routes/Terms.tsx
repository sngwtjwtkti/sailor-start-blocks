import { createFileRoute } from '@tanstack/react-router';

export const Route=createFileRoute('/Terms')({
  head:()=>({meta:[{title:'Terms of Service — Sailor'},{name:'description',content:'Read Sailor’s terms of service.'},{property:'og:title',content:'Terms of Service — Sailor'},{property:'og:description',content:'Read Sailor’s terms of service.'},{property:'og:type',content:'website'},{name:'twitter:card',content:'summary_large_image'}]}),
  server:{handlers:{GET:async()=>{const {serveLegalPage}=await import('@/lib/legal-documents.server');return serveLegalPage('terms')}}},
});