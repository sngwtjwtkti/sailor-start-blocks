DO $$ DECLARE u uuid; g uuid; image_a uuid; image_b uuid; message_a uuid; message_b uuid; result jsonb; b uuid; rejected boolean; BEGIN
 SELECT user_id INTO u FROM public.unlimited_accounts LIMIT 1;
 IF u IS NULL THEN RAISE EXCEPTION 'Needs the configured testing account'; END IF;
 BEGIN
  INSERT INTO public.games(owner_id,prompt,title) VALUES(u,'Reference regression only','Reference regression') RETURNING id INTO g;
  image_a:=gen_random_uuid();image_b:=gen_random_uuid();
  INSERT INTO public.creator_images(id,owner_id,path,name,mime,bytes) VALUES(image_a,u,u::text||'/'||image_a::text||'.jpg','Reference A','image/jpeg',100),(image_b,u,u::text||'/'||image_b::text||'.jpg','Reference B','image/jpeg',100);
  INSERT INTO public.messages(game_id,owner_id,content,image_ids) VALUES(g,u,'same request',ARRAY[image_a]) RETURNING id INTO message_a;
  INSERT INTO public.messages(game_id,owner_id,content,image_ids) VALUES(g,u,'same request',ARRAY[image_b]) RETURNING id INTO message_b;
  result:=public.request_creator_build(u,message_a);b:=(result->>'build_id')::uuid;
  IF (SELECT image_ids FROM public.builds WHERE id=b) IS DISTINCT FROM ARRAY[image_a] THEN RAISE EXCEPTION 'Wrong images: latest same-text message must not win'; END IF;
  IF (public.request_creator_build(u,message_a)->>'build_id')::uuid<>b THEN RAISE EXCEPTION 'Retry created duplicate paid job'; END IF;
  UPDATE public.builds SET status='paused',checkpoint_path='test-only-checkpoint' WHERE id=b;
  result:=public.request_creator_build(u,message_b);
  IF (SELECT checkpoint_path FROM public.builds WHERE id=(result->>'build_id')::uuid) IS NOT NULL THEN RAISE EXCEPTION 'Different reference reused old checkpoint'; END IF;
  rejected:=false;BEGIN PERFORM public.request_creator_build(gen_random_uuid(),message_a);EXCEPTION WHEN OTHERS THEN rejected:=SQLERRM LIKE '%SOURCE_MESSAGE_NOT_FOUND%'; END;
  IF NOT rejected THEN RAISE EXCEPTION 'Foreign creator accepted'; END IF;
  RAISE EXCEPTION SQLSTATE 'Z0001' USING MESSAGE='rollback successful assertions';
 EXCEPTION WHEN SQLSTATE 'Z0001' THEN RAISE NOTICE 'Exact attachment identity, duplicate retry, different-image checkpoints and owner isolation passed; all temporary rows rolled back'; END;
END $$;
UPDATE public.engine_release_policy SET expected_release='a7a63e80464eb618752633eb49177ef1ffb485a51258ad970b70b6c62c0c2815',updated_at=now() WHERE id=true;