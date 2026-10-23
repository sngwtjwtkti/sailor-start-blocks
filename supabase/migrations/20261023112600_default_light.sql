ALTER TABLE public.profiles ALTER COLUMN appearance SET DEFAULT 'light';
UPDATE public.profiles SET appearance='light' WHERE appearance='dark';
