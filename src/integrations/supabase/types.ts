export type Json =
  | string
  | number
  | boolean
  | null
  | { [key: string]: Json | undefined }
  | Json[]

export type Database = {
  // Allows to automatically instantiate createClient with right options
  // instead of createClient<Database, { PostgrestVersion: 'XX' }>(URL, KEY)
  __InternalSupabase: {
    PostgrestVersion: "14.18"
  }
  public: {
    Tables: {
      admin_diagnostics: {
        Row: {
          build_id: string | null
          created_at: string
          id: string
          logs: string
          owner_id: string
          report: string | null
          status: string
          updated_at: string
        }
        ComputedFields: never
        Insert: {
          build_id?: string | null
          created_at?: string
          id?: string
          logs: string
          owner_id: string
          report?: string | null
          status?: string
          updated_at?: string
        }
        Update: {
          build_id?: string | null
          created_at?: string
          id?: string
          logs?: string
          owner_id?: string
          report?: string | null
          status?: string
          updated_at?: string
        }
        Relationships: [
          {
            foreignKeyName: "admin_diagnostics_build_id_fkey"
            columns: ["build_id"]
            isOneToOne: false
            referencedRelation: "builds"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "admin_diagnostics_owner_id_fkey"
            columns: ["owner_id"]
            isOneToOne: false
            referencedRelation: "profiles"
            referencedColumns: ["id"]
          },
        ]
      }
      android_apps: {
        Row: {
          aab_path: string | null
          app_name: string
          created_at: string
          error: string | null
          finished_at: string | null
          game_id: string
          game_version: number | null
          owner_id: string
          package_name: string
          play_sha256: string | null
          requested_at: string
          start_url: string | null
          started_at: string | null
          status: string
          updated_at: string
          upload_sha256: string | null
          version_code: number
          version_name: string
          worker: string | null
        }
        ComputedFields: never
        Insert: {
          aab_path?: string | null
          app_name: string
          created_at?: string
          error?: string | null
          finished_at?: string | null
          game_id: string
          game_version?: number | null
          owner_id: string
          package_name: string
          play_sha256?: string | null
          requested_at?: string
          start_url?: string | null
          started_at?: string | null
          status?: string
          updated_at?: string
          upload_sha256?: string | null
          version_code?: number
          version_name?: string
          worker?: string | null
        }
        Update: {
          aab_path?: string | null
          app_name?: string
          created_at?: string
          error?: string | null
          finished_at?: string | null
          game_id?: string
          game_version?: number | null
          owner_id?: string
          package_name?: string
          play_sha256?: string | null
          requested_at?: string
          start_url?: string | null
          started_at?: string | null
          status?: string
          updated_at?: string
          upload_sha256?: string | null
          version_code?: number
          version_name?: string
          worker?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "android_apps_game_id_fkey"
            columns: ["game_id"]
            isOneToOne: true
            referencedRelation: "games"
            referencedColumns: ["id"]
          },
        ]
      }
      app_private_config: {
        Row: {
          key: string
          value: string
        }
        ComputedFields: never
        Insert: {
          key: string
          value: string
        }
        Update: {
          key?: string
          value?: string
        }
        Relationships: []
      }
      assets: {
        Row: {
          brief: string
          code: string | null
          created_at: string
          id: string
          key: string
          kind: string
          markup: string | null
          qa: Json | null
          uses: number
          view: string | null
        }
        ComputedFields: never
        Insert: {
          brief: string
          code?: string | null
          created_at?: string
          id?: string
          key: string
          kind: string
          markup?: string | null
          qa?: Json | null
          uses?: number
          view?: string | null
        }
        Update: {
          brief?: string
          code?: string | null
          created_at?: string
          id?: string
          key?: string
          kind?: string
          markup?: string | null
          qa?: Json | null
          uses?: number
          view?: string | null
        }
        Relationships: []
      }
      bug_reports: {
        Row: {
          created_at: string
          description: string
          id: string
          image_ids: string[]
          owner_id: string
          page: string
          status: string
          updated_at: string
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          description: string
          id?: string
          image_ids?: string[]
          owner_id: string
          page?: string
          status?: string
          updated_at?: string
        }
        Update: {
          created_at?: string
          description?: string
          id?: string
          image_ids?: string[]
          owner_id?: string
          page?: string
          status?: string
          updated_at?: string
        }
        Relationships: [
          {
            foreignKeyName: "bug_reports_owner_id_fkey"
            columns: ["owner_id"]
            isOneToOne: false
            referencedRelation: "profiles"
            referencedColumns: ["id"]
          },
        ]
      }
      build_events: {
        Row: {
          build_id: string
          checkpoint_bytes: number | null
          checkpoint_parts: number | null
          checkpoint_path: string | null
          checkpoint_round: number | null
          created_at: string
          details: NonNullable<Json>
          id: string
          kind: string
          previous_worker: string | null
          source_build_id: string | null
          worker: string | null
        }
        ComputedFields: never
        Insert: {
          build_id: string
          checkpoint_bytes?: number | null
          checkpoint_parts?: number | null
          checkpoint_path?: string | null
          checkpoint_round?: number | null
          created_at?: string
          details?: NonNullable<Json>
          id?: string
          kind: string
          previous_worker?: string | null
          source_build_id?: string | null
          worker?: string | null
        }
        Update: {
          build_id?: string
          checkpoint_bytes?: number | null
          checkpoint_parts?: number | null
          checkpoint_path?: string | null
          checkpoint_round?: number | null
          created_at?: string
          details?: NonNullable<Json>
          id?: string
          kind?: string
          previous_worker?: string | null
          source_build_id?: string | null
          worker?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "build_events_build_id_fkey"
            columns: ["build_id"]
            isOneToOne: false
            referencedRelation: "builds"
            referencedColumns: ["id"]
          },
        ]
      }
      builds: {
        Row: {
          attempts: number
          checkpoint_path: string | null
          cost_usd: number
          created_at: string
          credits_spent: number
          engine_release: string | null
          error: string | null
          finished_at: string | null
          game_id: string
          heartbeat_at: string | null
          id: string
          image_ids: string[]
          message_id: string | null
          owner_id: string
          paused_at: string | null
          qa_report: Json | null
          request: string | null
          requeues: number
          source_message_id: string | null
          started_at: string | null
          status: Database["public"]["Enums"]["build_status"]
          stop_requested: boolean
          version: number | null
          worker: string | null
        }
        ComputedFields: never
        Insert: {
          attempts?: number
          checkpoint_path?: string | null
          cost_usd?: number
          created_at?: string
          credits_spent?: number
          engine_release?: string | null
          error?: string | null
          finished_at?: string | null
          game_id: string
          heartbeat_at?: string | null
          id?: string
          image_ids?: string[]
          message_id?: string | null
          owner_id: string
          paused_at?: string | null
          qa_report?: Json | null
          request?: string | null
          requeues?: number
          source_message_id?: string | null
          started_at?: string | null
          status?: Database["public"]["Enums"]["build_status"]
          stop_requested?: boolean
          version?: number | null
          worker?: string | null
        }
        Update: {
          attempts?: number
          checkpoint_path?: string | null
          cost_usd?: number
          created_at?: string
          credits_spent?: number
          engine_release?: string | null
          error?: string | null
          finished_at?: string | null
          game_id?: string
          heartbeat_at?: string | null
          id?: string
          image_ids?: string[]
          message_id?: string | null
          owner_id?: string
          paused_at?: string | null
          qa_report?: Json | null
          request?: string | null
          requeues?: number
          source_message_id?: string | null
          started_at?: string | null
          status?: Database["public"]["Enums"]["build_status"]
          stop_requested?: boolean
          version?: number | null
          worker?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "builds_game_id_fkey"
            columns: ["game_id"]
            isOneToOne: false
            referencedRelation: "games"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "builds_message_id_fkey"
            columns: ["message_id"]
            isOneToOne: false
            referencedRelation: "messages"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "builds_source_message_id_fkey"
            columns: ["source_message_id"]
            isOneToOne: false
            referencedRelation: "messages"
            referencedColumns: ["id"]
          },
        ]
      }
      creator_images: {
        Row: {
          bytes: number
          created_at: string
          id: string
          mime: string
          name: string
          owner_id: string
          path: string
          updated_at: string
        }
        ComputedFields: never
        Insert: {
          bytes: number
          created_at?: string
          id?: string
          mime: string
          name: string
          owner_id: string
          path: string
          updated_at?: string
        }
        Update: {
          bytes?: number
          created_at?: string
          id?: string
          mime?: string
          name?: string
          owner_id?: string
          path?: string
          updated_at?: string
        }
        Relationships: [
          {
            foreignKeyName: "creator_images_owner_id_fkey"
            columns: ["owner_id"]
            isOneToOne: false
            referencedRelation: "profiles"
            referencedColumns: ["id"]
          },
        ]
      }
      credit_ledger: {
        Row: {
          build_id: string | null
          cost_usd: number
          created_at: string
          delta: number
          game_id: string | null
          id: string
          kind: string
          model: string | null
          note: string | null
          payment_amount_minor: number | null
          payment_currency: string | null
          price_usd: number
          ref: string | null
          tokens: Json | null
          user_id: string
        }
        ComputedFields: never
        Insert: {
          build_id?: string | null
          cost_usd?: number
          created_at?: string
          delta: number
          game_id?: string | null
          id?: string
          kind: string
          model?: string | null
          note?: string | null
          payment_amount_minor?: number | null
          payment_currency?: string | null
          price_usd?: number
          ref?: string | null
          tokens?: Json | null
          user_id: string
        }
        Update: {
          build_id?: string | null
          cost_usd?: number
          created_at?: string
          delta?: number
          game_id?: string | null
          id?: string
          kind?: string
          model?: string | null
          note?: string | null
          payment_amount_minor?: number | null
          payment_currency?: string | null
          price_usd?: number
          ref?: string | null
          tokens?: Json | null
          user_id?: string
        }
        Relationships: []
      }
      credit_packs: {
        Row: {
          active: boolean
          credits: number
          id: string
          name: string
          price_id: string | null
          price_usd: number
          sort: number
        }
        ComputedFields: never
        Insert: {
          active?: boolean
          credits: number
          id: string
          name: string
          price_id?: string | null
          price_usd: number
          sort?: number
        }
        Update: {
          active?: boolean
          credits?: number
          id?: string
          name?: string
          price_id?: string | null
          price_usd?: number
          sort?: number
        }
        Relationships: []
      }
      economics: {
        Row: {
          compute_usd_per_min: number
          credit_usd: number
          fallback_model: string
          id: boolean
          markup: number
          signup_credits: number
          updated_at: string
        }
        ComputedFields: never
        Insert: {
          compute_usd_per_min?: number
          credit_usd?: number
          fallback_model?: string
          id?: boolean
          markup?: number
          signup_credits?: number
          updated_at?: string
        }
        Update: {
          compute_usd_per_min?: number
          credit_usd?: number
          fallback_model?: string
          id?: boolean
          markup?: number
          signup_credits?: number
          updated_at?: string
        }
        Relationships: []
      }
      engine_release_policy: {
        Row: {
          expected_release: string
          id: boolean
          updated_at: string
        }
        ComputedFields: never
        Insert: {
          expected_release: string
          id?: boolean
          updated_at?: string
        }
        Update: {
          expected_release?: string
          id?: boolean
          updated_at?: string
        }
        Relationships: []
      }
      engine_workers: {
        Row: {
          created_at: string
          release: string
          updated_at: string
          version: string
          worker: string
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          release: string
          updated_at?: string
          version: string
          worker: string
        }
        Update: {
          created_at?: string
          release?: string
          updated_at?: string
          version?: string
          worker?: string
        }
        Relationships: []
      }
      game_addresses: {
        Row: {
          created_at: string
          slug: string
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          slug: string
        }
        Update: {
          created_at?: string
          slug?: string
        }
        Relationships: []
      }
      game_players: {
        Row: {
          created_at: string
          game_id: string
          id: string
          last_seen: string
          name: string
          token_hash: string
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          game_id: string
          id?: string
          last_seen?: string
          name?: string
          token_hash: string
        }
        Update: {
          created_at?: string
          game_id?: string
          id?: string
          last_seen?: string
          name?: string
          token_hash?: string
        }
        Relationships: [
          {
            foreignKeyName: "game_players_game_id_fkey"
            columns: ["game_id"]
            isOneToOne: false
            referencedRelation: "games"
            referencedColumns: ["id"]
          },
        ]
      }
      game_purchases: {
        Row: {
          access_key: string
          amount_cents: number
          buyer: string
          created_at: string
          creator_cents: number
          game_id: string
          id: string
          stripe_session: string
        }
        ComputedFields: never
        Insert: {
          access_key?: string
          amount_cents: number
          buyer: string
          created_at?: string
          creator_cents?: number
          game_id: string
          id?: string
          stripe_session: string
        }
        Update: {
          access_key?: string
          amount_cents?: number
          buyer?: string
          created_at?: string
          creator_cents?: number
          game_id?: string
          id?: string
          stripe_session?: string
        }
        Relationships: [
          {
            foreignKeyName: "game_purchases_game_id_fkey"
            columns: ["game_id"]
            isOneToOne: false
            referencedRelation: "games"
            referencedColumns: ["id"]
          },
        ]
      }
      game_ratings: {
        Row: {
          created_at: string
          game_id: string
          stars: number
          user_id: string
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          game_id: string
          stars: number
          user_id: string
        }
        Update: {
          created_at?: string
          game_id?: string
          stars?: number
          user_id?: string
        }
        Relationships: [
          {
            foreignKeyName: "game_ratings_game_id_fkey"
            columns: ["game_id"]
            isOneToOne: false
            referencedRelation: "games"
            referencedColumns: ["id"]
          },
        ]
      }
      game_reports: {
        Row: {
          created_at: string
          detail: string | null
          game_id: string
          id: string
          reason: string
          reporter_id: string | null
          status: string
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          detail?: string | null
          game_id: string
          id?: string
          reason: string
          reporter_id?: string | null
          status?: string
        }
        Update: {
          created_at?: string
          detail?: string | null
          game_id?: string
          id?: string
          reason?: string
          reporter_id?: string | null
          status?: string
        }
        Relationships: [
          {
            foreignKeyName: "game_reports_game_id_fkey"
            columns: ["game_id"]
            isOneToOne: false
            referencedRelation: "games"
            referencedColumns: ["id"]
          },
        ]
      }
      game_saves: {
        Row: {
          game_id: string
          key: string
          player_id: string
          updated_at: string
          value: NonNullable<Json>
        }
        ComputedFields: never
        Insert: {
          game_id: string
          key: string
          player_id: string
          updated_at?: string
          value: NonNullable<Json>
        }
        Update: {
          game_id?: string
          key?: string
          player_id?: string
          updated_at?: string
          value?: NonNullable<Json>
        }
        Relationships: [
          {
            foreignKeyName: "game_saves_game_id_fkey"
            columns: ["game_id"]
            isOneToOne: false
            referencedRelation: "games"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "game_saves_player_id_fkey"
            columns: ["player_id"]
            isOneToOne: false
            referencedRelation: "game_players"
            referencedColumns: ["id"]
          },
        ]
      }
      game_scores: {
        Row: {
          board: string
          created_at: string
          game_id: string
          id: string
          player_id: string
          score: number
        }
        ComputedFields: never
        Insert: {
          board?: string
          created_at?: string
          game_id: string
          id?: string
          player_id: string
          score: number
        }
        Update: {
          board?: string
          created_at?: string
          game_id?: string
          id?: string
          player_id?: string
          score?: number
        }
        Relationships: [
          {
            foreignKeyName: "game_scores_game_id_fkey"
            columns: ["game_id"]
            isOneToOne: false
            referencedRelation: "games"
            referencedColumns: ["id"]
          },
          {
            foreignKeyName: "game_scores_player_id_fkey"
            columns: ["player_id"]
            isOneToOne: false
            referencedRelation: "game_players"
            referencedColumns: ["id"]
          },
        ]
      }
      game_stats: {
        Row: {
          game_id: string
          last_played_at: string | null
          plays: number
          rating_count: number
          rating_sum: number
          remixes: number
          updated_at: string
        }
        ComputedFields: never
        Insert: {
          game_id: string
          last_played_at?: string | null
          plays?: number
          rating_count?: number
          rating_sum?: number
          remixes?: number
          updated_at?: string
        }
        Update: {
          game_id?: string
          last_played_at?: string | null
          plays?: number
          rating_count?: number
          rating_sum?: number
          remixes?: number
          updated_at?: string
        }
        Relationships: [
          {
            foreignKeyName: "game_stats_game_id_fkey"
            columns: ["game_id"]
            isOneToOne: true
            referencedRelation: "games"
            referencedColumns: ["id"]
          },
        ]
      }
      game_versions: {
        Row: {
          bundle_path: string | null
          created_at: string
          game_id: string
          id: string
          manifest: NonNullable<Json>
          owner_id: string
          qa_report: Json | null
          version: number
        }
        ComputedFields: never
        Insert: {
          bundle_path?: string | null
          created_at?: string
          game_id: string
          id?: string
          manifest?: NonNullable<Json>
          owner_id: string
          qa_report?: Json | null
          version: number
        }
        Update: {
          bundle_path?: string | null
          created_at?: string
          game_id?: string
          id?: string
          manifest?: NonNullable<Json>
          owner_id?: string
          qa_report?: Json | null
          version?: number
        }
        Relationships: [
          {
            foreignKeyName: "game_versions_game_id_fkey"
            columns: ["game_id"]
            isOneToOne: false
            referencedRelation: "games"
            referencedColumns: ["id"]
          },
        ]
      }
      games: {
        Row: {
          category: string | null
          cf_hostname_id: string | null
          created_at: string
          custom_domain: string | null
          domain_status: string
          genre: string | null
          id: string
          is_public: boolean
          liked: boolean
          manifest: NonNullable<Json>
          owner_id: string
          price_cents: number | null
          prompt: string
          review_flags: NonNullable<Json>
          review_status: string
          reviewed_at: string | null
          slug: string | null
          status: Database["public"]["Enums"]["game_status"]
          thumbnail_path: string | null
          title: string
          updated_at: string
          version: number
        }
        ComputedFields: never
        Insert: {
          category?: string | null
          cf_hostname_id?: string | null
          created_at?: string
          custom_domain?: string | null
          domain_status?: string
          genre?: string | null
          id?: string
          is_public?: boolean
          liked?: boolean
          manifest?: NonNullable<Json>
          owner_id?: string
          price_cents?: number | null
          prompt: string
          review_flags?: NonNullable<Json>
          review_status?: string
          reviewed_at?: string | null
          slug?: string | null
          status?: Database["public"]["Enums"]["game_status"]
          thumbnail_path?: string | null
          title?: string
          updated_at?: string
          version?: number
        }
        Update: {
          category?: string | null
          cf_hostname_id?: string | null
          created_at?: string
          custom_domain?: string | null
          domain_status?: string
          genre?: string | null
          id?: string
          is_public?: boolean
          liked?: boolean
          manifest?: NonNullable<Json>
          owner_id?: string
          price_cents?: number | null
          prompt?: string
          review_flags?: NonNullable<Json>
          review_status?: string
          reviewed_at?: string | null
          slug?: string | null
          status?: Database["public"]["Enums"]["game_status"]
          thumbnail_path?: string | null
          title?: string
          updated_at?: string
          version?: number
        }
        Relationships: []
      }
      legal_documents: {
        Row: {
          body: string
          created_at: string
          published: boolean
          slug: string
          title: string
          updated_at: string
        }
        ComputedFields: never
        Insert: {
          body?: string
          created_at?: string
          published?: boolean
          slug: string
          title: string
          updated_at?: string
        }
        Update: {
          body?: string
          created_at?: string
          published?: boolean
          slug?: string
          title?: string
          updated_at?: string
        }
        Relationships: []
      }
      messages: {
        Row: {
          content: string
          created_at: string
          game_id: string
          id: string
          image_ids: string[]
          kind: Database["public"]["Enums"]["message_kind"]
          owner_id: string
          pending: boolean
          progress: number
          role: Database["public"]["Enums"]["message_role"]
          seq: number
          state: string | null
        }
        ComputedFields: never
        Insert: {
          content?: string
          created_at?: string
          game_id: string
          id?: string
          image_ids?: string[]
          kind?: Database["public"]["Enums"]["message_kind"]
          owner_id?: string
          pending?: boolean
          progress?: number
          role?: Database["public"]["Enums"]["message_role"]
          seq?: never
          state?: string | null
        }
        Update: {
          content?: string
          created_at?: string
          game_id?: string
          id?: string
          image_ids?: string[]
          kind?: Database["public"]["Enums"]["message_kind"]
          owner_id?: string
          pending?: boolean
          progress?: number
          role?: Database["public"]["Enums"]["message_role"]
          seq?: never
          state?: string | null
        }
        Relationships: [
          {
            foreignKeyName: "messages_game_id_fkey"
            columns: ["game_id"]
            isOneToOne: false
            referencedRelation: "games"
            referencedColumns: ["id"]
          },
        ]
      }
      meter_holds: {
        Row: {
          amount: number
          build_id: string
          created_at: string
          id: string
          user_id: string
        }
        ComputedFields: never
        Insert: {
          amount: number
          build_id: string
          created_at?: string
          id?: string
          user_id: string
        }
        Update: {
          amount?: number
          build_id?: string
          created_at?: string
          id?: string
          user_id?: string
        }
        Relationships: []
      }
      model_rates: {
        Row: {
          cache_read_usd_mtok: number
          cache_write_usd_mtok: number
          input_usd_mtok: number
          output_usd_mtok: number
          prefix: string
          updated_at: string
        }
        ComputedFields: never
        Insert: {
          cache_read_usd_mtok: number
          cache_write_usd_mtok: number
          input_usd_mtok: number
          output_usd_mtok: number
          prefix: string
          updated_at?: string
        }
        Update: {
          cache_read_usd_mtok?: number
          cache_write_usd_mtok?: number
          input_usd_mtok?: number
          output_usd_mtok?: number
          prefix?: string
          updated_at?: string
        }
        Relationships: []
      }
      modules: {
        Row: {
          category: string
          code_path: string | null
          created_at: string
          description: string | null
          genre: string | null
          id: string
          manifest: NonNullable<Json>
          published: boolean
          slug: string
          version: string
        }
        ComputedFields: never
        Insert: {
          category: string
          code_path?: string | null
          created_at?: string
          description?: string | null
          genre?: string | null
          id?: string
          manifest?: NonNullable<Json>
          published?: boolean
          slug: string
          version: string
        }
        Update: {
          category?: string
          code_path?: string | null
          created_at?: string
          description?: string | null
          genre?: string | null
          id?: string
          manifest?: NonNullable<Json>
          published?: boolean
          slug?: string
          version?: string
        }
        Relationships: []
      }
      profiles: {
        Row: {
          appearance: string
          auto_topup: boolean
          auto_topup_pack: string | null
          auto_topup_threshold: number
          avatar_url: string | null
          created_at: string
          currency: string
          display_name: string | null
          id: string
          language: string
          notif_prefs: NonNullable<Json>
          plan: string
          stripe_customer_id: string | null
          updated_at: string
        }
        ComputedFields: never
        Insert: {
          appearance?: string
          auto_topup?: boolean
          auto_topup_pack?: string | null
          auto_topup_threshold?: number
          avatar_url?: string | null
          created_at?: string
          currency?: string
          display_name?: string | null
          id: string
          language?: string
          notif_prefs?: NonNullable<Json>
          plan?: string
          stripe_customer_id?: string | null
          updated_at?: string
        }
        Update: {
          appearance?: string
          auto_topup?: boolean
          auto_topup_pack?: string | null
          auto_topup_threshold?: number
          avatar_url?: string | null
          created_at?: string
          currency?: string
          display_name?: string | null
          id?: string
          language?: string
          notif_prefs?: NonNullable<Json>
          plan?: string
          stripe_customer_id?: string | null
          updated_at?: string
        }
        Relationships: []
      }
      push_broadcasts: {
        Row: {
          body: string
          created_at: string
          failed: number
          game_id: string
          id: string
          owner_id: string
          sent: number
          title: string
        }
        ComputedFields: never
        Insert: {
          body: string
          created_at?: string
          failed?: number
          game_id: string
          id?: string
          owner_id: string
          sent?: number
          title: string
        }
        Update: {
          body?: string
          created_at?: string
          failed?: number
          game_id?: string
          id?: string
          owner_id?: string
          sent?: number
          title?: string
        }
        Relationships: [
          {
            foreignKeyName: "push_broadcasts_game_id_fkey"
            columns: ["game_id"]
            isOneToOne: false
            referencedRelation: "games"
            referencedColumns: ["id"]
          },
        ]
      }
      push_subscriptions: {
        Row: {
          auth: string
          created_at: string
          endpoint: string
          game_id: string
          id: string
          p256dh: string
        }
        ComputedFields: never
        Insert: {
          auth: string
          created_at?: string
          endpoint: string
          game_id: string
          id?: string
          p256dh: string
        }
        Update: {
          auth?: string
          created_at?: string
          endpoint?: string
          game_id?: string
          id?: string
          p256dh?: string
        }
        Relationships: [
          {
            foreignKeyName: "push_subscriptions_game_id_fkey"
            columns: ["game_id"]
            isOneToOne: false
            referencedRelation: "games"
            referencedColumns: ["id"]
          },
        ]
      }
      unlimited_accounts: {
        Row: {
          created_at: string
          note: string | null
          user_id: string
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          note?: string | null
          user_id: string
        }
        Update: {
          created_at?: string
          note?: string | null
          user_id?: string
        }
        Relationships: [
          {
            foreignKeyName: "unlimited_accounts_user_id_fkey"
            columns: ["user_id"]
            isOneToOne: true
            referencedRelation: "profiles"
            referencedColumns: ["id"]
          },
        ]
      }
      user_fcm_tokens: {
        Row: {
          created_at: string
          id: string
          token: string
          user_id: string
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          id?: string
          token: string
          user_id: string
        }
        Update: {
          created_at?: string
          id?: string
          token?: string
          user_id?: string
        }
        Relationships: []
      }
      user_push_subscriptions: {
        Row: {
          auth: string
          created_at: string
          endpoint: string
          id: string
          p256dh: string
          user_agent: string | null
          user_id: string
        }
        ComputedFields: never
        Insert: {
          auth: string
          created_at?: string
          endpoint: string
          id?: string
          p256dh: string
          user_agent?: string | null
          user_id: string
        }
        Update: {
          auth?: string
          created_at?: string
          endpoint?: string
          id?: string
          p256dh?: string
          user_agent?: string | null
          user_id?: string
        }
        Relationships: []
      }
      user_roles: {
        Row: {
          created_at: string
          id: string
          role: string
          user_id: string
        }
        ComputedFields: never
        Insert: {
          created_at?: string
          id?: string
          role: string
          user_id: string
        }
        Update: {
          created_at?: string
          id?: string
          role?: string
          user_id?: string
        }
        Relationships: []
      }
      wallets: {
        Row: {
          balance: number
          held: number
          lifetime_purchased: number
          lifetime_spent: number
          updated_at: string
          user_id: string
        }
        ComputedFields: never
        Insert: {
          balance?: number
          held?: number
          lifetime_purchased?: number
          lifetime_spent?: number
          updated_at?: string
          user_id: string
        }
        Update: {
          balance?: number
          held?: number
          lifetime_purchased?: number
          lifetime_spent?: number
          updated_at?: string
          user_id?: string
        }
        Relationships: [
          {
            foreignKeyName: "wallets_user_id_fkey"
            columns: ["user_id"]
            isOneToOne: true
            referencedRelation: "profiles"
            referencedColumns: ["id"]
          },
        ]
      }
    }
    Views: {
      [_ in never]: never
    }
    Functions: {
      android_assetlinks: {
        Args: { _domain: string; _slug: string }
        Returns: {
          fingerprints: string[]
          package_name: string
        }[]
      }
      claim_android_build: {
        Args: { _release: string; _worker: string }
        Returns: {
          aab_path: string | null
          app_name: string
          created_at: string
          error: string | null
          finished_at: string | null
          game_id: string
          game_version: number | null
          owner_id: string
          package_name: string
          play_sha256: string | null
          requested_at: string
          start_url: string | null
          started_at: string | null
          status: string
          updated_at: string
          upload_sha256: string | null
          version_code: number
          version_name: string
          worker: string | null
        }[]
        SetofOptions: {
          from: "*"
          to: "android_apps"
          isOneToOne: false
          isSetofReturn: true
        }
      }
      claim_engine_build: {
        Args: { _build: string; _release: string; _worker: string }
        Returns: {
          attempts: number
          checkpoint_path: string | null
          cost_usd: number
          created_at: string
          credits_spent: number
          engine_release: string | null
          error: string | null
          finished_at: string | null
          game_id: string
          heartbeat_at: string | null
          id: string
          image_ids: string[]
          message_id: string | null
          owner_id: string
          paused_at: string | null
          qa_report: Json | null
          request: string | null
          requeues: number
          source_message_id: string | null
          started_at: string | null
          status: Database["public"]["Enums"]["build_status"]
          stop_requested: boolean
          version: number | null
          worker: string | null
        }[]
        SetofOptions: {
          from: "*"
          to: "builds"
          isOneToOne: false
          isSetofReturn: true
        }
      }
      claude_cost: {
        Args: {
          _cr: number
          _cw: number
          _in: number
          _model: string
          _out: number
        }
        Returns: number
      }
      delete_game: { Args: { _game: string }; Returns: Json }
      ensure_wallet: { Args: { _user: string }; Returns: undefined }
      game_slug_available: {
        Args: { _game: string; _slug: string }
        Returns: boolean
      }
      grant_credits: {
        Args: {
          _credits: number
          _kind: string
          _note?: string
          _price_usd?: number
          _ref: string
          _user: string
        }
        Returns: boolean
      }
      is_sailor_owner: { Args: Record<PropertyKey, never>; Returns: boolean }
      is_unlimited: { Args: { _user: string }; Returns: boolean }
      kit_get: {
        Args: { _game: string; _key: string; _player: string; _token: string }
        Returns: Json
      }
      kit_join: { Args: { _game: string; _name?: string }; Returns: Json }
      kit_leaderboard: {
        Args: { _board?: string; _game: string; _limit?: number }
        Returns: {
          name: string
          player: string
          score: number
        }[]
      }
      kit_player: {
        Args: { _game: string; _player: string; _token: string }
        Returns: boolean
      }
      kit_rename: {
        Args: { _game: string; _name: string; _player: string; _token: string }
        Returns: undefined
      }
      kit_score: {
        Args: {
          _board?: string
          _game: string
          _player: string
          _score: number
          _token: string
        }
        Returns: Json
      }
      kit_set: {
        Args: {
          _game: string
          _key: string
          _player: string
          _token: string
          _value: Json
        }
        Returns: undefined
      }
      list_public_games: { Args: { _limit?: number }; Returns: Json }
      meter_begin: {
        Args: {
          _build: string
          _in_est: number
          _max_out: number
          _model: string
        }
        Returns: Json
      }
      meter_compute: {
        Args: { _build: string; _seconds: number }
        Returns: undefined
      }
      meter_end: {
        Args: {
          _build: string
          _cr: number
          _cw: number
          _hold: string
          _in: number
          _model: string
          _out: number
        }
        Returns: Json
      }
      meter_release: { Args: { _build: string }; Returns: undefined }
      notify_event: {
        Args: {
          _body: string
          _event: string
          _game: string
          _title: string
          _url: string
          _user: string
        }
        Returns: undefined
      }
      public_game_bundle: {
        Args: { _game: string }
        Returns: {
          bundle_path: string
          title: string
        }[]
      }
      public_game_by_host: {
        Args: { _domain: string; _slug: string }
        Returns: {
          bundle_path: string
          id: string
          title: string
          watermark: boolean
        }[]
      }
      record_checkpoint_recovery: {
        Args: {
          _build: string
          _bytes: number
          _parts: number
          _path: string
          _round: number
          _source: string
          _worker: string
        }
        Returns: boolean
      }
      register_engine_worker: {
        Args: { _release: string; _version: string; _worker: string }
        Returns: boolean
      }
      rename_game_address: {
        Args: { _game: string; _slug: string }
        Returns: Json
      }
      request_android_build: {
        Args: { _app_name?: string; _game: string }
        Returns: {
          aab_path: string | null
          app_name: string
          created_at: string
          error: string | null
          finished_at: string | null
          game_id: string
          game_version: number | null
          owner_id: string
          package_name: string
          play_sha256: string | null
          requested_at: string
          start_url: string | null
          started_at: string | null
          status: string
          updated_at: string
          upload_sha256: string | null
          version_code: number
          version_name: string
          worker: string | null
        }
        SetofOptions: {
          from: "*"
          to: "android_apps"
          isOneToOne: true
          isSetofReturn: false
        }
      }
      request_creator_build: {
        Args: { _daily_limit?: number; _owner: string; _source: string }
        Returns: Json
      }
      resume_build: { Args: { _build: string }; Returns: Json }
      set_android_play_fingerprint: {
        Args: { _game: string; _sha: string }
        Returns: undefined
      }
      stop_build: { Args: { _build: string }; Returns: Json }
      store_apply_review: {
        Args: { _flags?: Json; _game: string; _status: string }
        Returns: undefined
      }
      store_categories: {
        Args: Record<PropertyKey, never>
        Returns: {
          category: string
          games: number
        }[]
      }
      store_creator: {
        Args: { _creator: string }
        Returns: {
          creator_id: string
          creator_name: string
          games: number
          joined: string
          plays: number
        }[]
      }
      store_feed: {
        Args: {
          _category?: string
          _creator?: string
          _limit?: number
          _offset?: number
          _q?: string
          _sort?: string
        }
        Returns: {
          category: string
          created_at: string
          creator_id: string
          creator_name: string
          id: string
          plays: number
          rating_avg: number
          rating_count: number
          slug: string
          thumbnail_path: string
          title: string
        }[]
      }
      store_game: {
        Args: { _slug: string }
        Returns: {
          category: string
          created_at: string
          creator_id: string
          creator_name: string
          id: string
          plays: number
          prompt: string
          rating_avg: number
          rating_count: number
          remixes: number
          slug: string
          thumbnail_path: string
          title: string
        }[]
      }
      store_rate: {
        Args: { _game: string; _stars: number }
        Returns: {
          rating_avg: number
          rating_count: number
        }[]
      }
      store_record_play: { Args: { _game: string }; Returns: undefined }
      store_remix: {
        Args: { _game: string }
        Returns: {
          creator_name: string
          prompt: string
          title: string
        }[]
      }
      store_report: {
        Args: { _detail?: string; _game: string; _reason: string }
        Returns: undefined
      }
      store_set_price: {
        Args: { _cents: number; _game: string }
        Returns: number
      }
    }
    Enums: {
      build_status: "queued" | "running" | "passed" | "failed" | "paused"
      game_status: "building" | "ready" | "failed"
      message_kind: "text" | "build"
      message_role: "user" | "sailor"
    }
    CompositeTypes: {
      [_ in never]: never
    }
  }
}

type DatabaseWithoutInternals = Omit<Database, "__InternalSupabase">

type DefaultSchema = DatabaseWithoutInternals[Extract<keyof Database, "public">]

export type Tables<
  DefaultSchemaTableNameOrOptions extends
    | keyof (DefaultSchema["Tables"] & DefaultSchema["Views"])
    | { schema: keyof DatabaseWithoutInternals },
  TableName extends (DefaultSchemaTableNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof (DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"] &
        DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Views"])
    : never) = never,
> = DefaultSchemaTableNameOrOptions extends {
  schema: keyof DatabaseWithoutInternals
}
  ? (DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"] &
      DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Views"])[TableName] extends {
      Row: infer R
    }
    ? R
    : never
  : DefaultSchemaTableNameOrOptions extends keyof (DefaultSchema["Tables"] &
        DefaultSchema["Views"])
    ? (DefaultSchema["Tables"] &
        DefaultSchema["Views"])[DefaultSchemaTableNameOrOptions] extends {
        Row: infer R
      }
      ? R
      : never
    : never

export type TablesInsert<
  DefaultSchemaTableNameOrOptions extends
    | keyof DefaultSchema["Tables"]
    | { schema: keyof DatabaseWithoutInternals },
  TableName extends (DefaultSchemaTableNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"]
    : never) = never,
> = DefaultSchemaTableNameOrOptions extends {
  schema: keyof DatabaseWithoutInternals
}
  ? DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"][TableName] extends {
      Insert: infer I
    }
    ? I
    : never
  : DefaultSchemaTableNameOrOptions extends keyof DefaultSchema["Tables"]
    ? DefaultSchema["Tables"][DefaultSchemaTableNameOrOptions] extends {
        Insert: infer I
      }
      ? I
      : never
    : never

export type TablesUpdate<
  DefaultSchemaTableNameOrOptions extends
    | keyof DefaultSchema["Tables"]
    | { schema: keyof DatabaseWithoutInternals },
  TableName extends (DefaultSchemaTableNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"]
    : never) = never,
> = DefaultSchemaTableNameOrOptions extends {
  schema: keyof DatabaseWithoutInternals
}
  ? DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"][TableName] extends {
      Update: infer U
    }
    ? U
    : never
  : DefaultSchemaTableNameOrOptions extends keyof DefaultSchema["Tables"]
    ? DefaultSchema["Tables"][DefaultSchemaTableNameOrOptions] extends {
        Update: infer U
      }
      ? U
      : never
    : never

export type Enums<
  DefaultSchemaEnumNameOrOptions extends
    | keyof DefaultSchema["Enums"]
    | { schema: keyof DatabaseWithoutInternals },
  EnumName extends (DefaultSchemaEnumNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof DatabaseWithoutInternals[DefaultSchemaEnumNameOrOptions["schema"]]["Enums"]
    : never) = never,
> = DefaultSchemaEnumNameOrOptions extends {
  schema: keyof DatabaseWithoutInternals
}
  ? DatabaseWithoutInternals[DefaultSchemaEnumNameOrOptions["schema"]]["Enums"][EnumName]
  : DefaultSchemaEnumNameOrOptions extends keyof DefaultSchema["Enums"]
    ? DefaultSchema["Enums"][DefaultSchemaEnumNameOrOptions]
    : never

export type CompositeTypes<
  PublicCompositeTypeNameOrOptions extends
    | keyof DefaultSchema["CompositeTypes"]
    | { schema: keyof DatabaseWithoutInternals },
  CompositeTypeName extends (PublicCompositeTypeNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof DatabaseWithoutInternals[PublicCompositeTypeNameOrOptions["schema"]]["CompositeTypes"]
    : never) = never,
> = PublicCompositeTypeNameOrOptions extends {
  schema: keyof DatabaseWithoutInternals
}
  ? DatabaseWithoutInternals[PublicCompositeTypeNameOrOptions["schema"]]["CompositeTypes"][CompositeTypeName]
  : PublicCompositeTypeNameOrOptions extends keyof DefaultSchema["CompositeTypes"]
    ? DefaultSchema["CompositeTypes"][PublicCompositeTypeNameOrOptions]
    : never

export const Constants = {
  public: {
    Enums: {
      build_status: ["queued", "running", "passed", "failed", "paused"],
      game_status: ["building", "ready", "failed"],
      message_kind: ["text", "build"],
      message_role: ["user", "sailor"],
    },
  },
} as const
