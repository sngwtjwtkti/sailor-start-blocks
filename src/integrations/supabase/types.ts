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
      builds: {
        Row: {
          attempts: number
          created_at: string
          error: string | null
          finished_at: string | null
          game_id: string
          id: string
          message_id: string | null
          owner_id: string
          qa_report: Json | null
          request: string | null
          requeues: number
          started_at: string | null
          status: Database["public"]["Enums"]["build_status"]
          version: number | null
          worker: string | null
        }
        Insert: {
          attempts?: number
          created_at?: string
          error?: string | null
          finished_at?: string | null
          game_id: string
          id?: string
          message_id?: string | null
          owner_id: string
          qa_report?: Json | null
          request?: string | null
          requeues?: number
          started_at?: string | null
          status?: Database["public"]["Enums"]["build_status"]
          version?: number | null
          worker?: string | null
        }
        Update: {
          attempts?: number
          created_at?: string
          error?: string | null
          finished_at?: string | null
          game_id?: string
          id?: string
          message_id?: string | null
          owner_id?: string
          qa_report?: Json | null
          request?: string | null
          requeues?: number
          started_at?: string | null
          status?: Database["public"]["Enums"]["build_status"]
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
        ]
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
      game_saves: {
        Row: {
          game_id: string
          key: string
          player_id: string
          updated_at: string
          value: Json
        }
        Insert: {
          game_id: string
          key: string
          player_id: string
          updated_at?: string
          value: Json
        }
        Update: {
          game_id?: string
          key?: string
          player_id?: string
          updated_at?: string
          value?: Json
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
      game_versions: {
        Row: {
          bundle_path: string | null
          created_at: string
          game_id: string
          id: string
          manifest: Json
          owner_id: string
          qa_report: Json | null
          version: number
        }
        Insert: {
          bundle_path?: string | null
          created_at?: string
          game_id: string
          id?: string
          manifest?: Json
          owner_id: string
          qa_report?: Json | null
          version: number
        }
        Update: {
          bundle_path?: string | null
          created_at?: string
          game_id?: string
          id?: string
          manifest?: Json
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
          cf_hostname_id: string | null
          created_at: string
          custom_domain: string | null
          domain_status: string
          genre: string | null
          id: string
          is_public: boolean
          liked: boolean
          manifest: Json
          owner_id: string
          prompt: string
          slug: string | null
          status: Database["public"]["Enums"]["game_status"]
          title: string
          updated_at: string
          version: number
        }
        Insert: {
          cf_hostname_id?: string | null
          created_at?: string
          custom_domain?: string | null
          domain_status?: string
          genre?: string | null
          id?: string
          is_public?: boolean
          liked?: boolean
          manifest?: Json
          owner_id?: string
          prompt: string
          slug?: string | null
          status?: Database["public"]["Enums"]["game_status"]
          title?: string
          updated_at?: string
          version?: number
        }
        Update: {
          cf_hostname_id?: string | null
          created_at?: string
          custom_domain?: string | null
          domain_status?: string
          genre?: string | null
          id?: string
          is_public?: boolean
          liked?: boolean
          manifest?: Json
          owner_id?: string
          prompt?: string
          slug?: string | null
          status?: Database["public"]["Enums"]["game_status"]
          title?: string
          updated_at?: string
          version?: number
        }
        Relationships: []
      }
      messages: {
        Row: {
          content: string
          created_at: string
          game_id: string
          id: string
          kind: Database["public"]["Enums"]["message_kind"]
          owner_id: string
          pending: boolean
          progress: number
          role: Database["public"]["Enums"]["message_role"]
          seq: number
          state: string | null
        }
        Insert: {
          content?: string
          created_at?: string
          game_id: string
          id?: string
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
      modules: {
        Row: {
          category: string
          code_path: string | null
          created_at: string
          description: string | null
          genre: string | null
          id: string
          manifest: Json
          published: boolean
          slug: string
          version: string
        }
        Insert: {
          category: string
          code_path?: string | null
          created_at?: string
          description?: string | null
          genre?: string | null
          id?: string
          manifest?: Json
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
          manifest?: Json
          published?: boolean
          slug?: string
          version?: string
        }
        Relationships: []
      }
      profiles: {
        Row: {
          avatar_url: string | null
          created_at: string
          display_name: string | null
          id: string
          language: string
          plan: string
          updated_at: string
        }
        Insert: {
          avatar_url?: string | null
          created_at?: string
          display_name?: string | null
          id: string
          language?: string
          plan?: string
          updated_at?: string
        }
        Update: {
          avatar_url?: string | null
          created_at?: string
          display_name?: string | null
          id?: string
          language?: string
          plan?: string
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
    }
    Views: {
      [_ in never]: never
    }
    Functions: {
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
    }
    Enums: {
      build_status: "queued" | "running" | "passed" | "failed"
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
      build_status: ["queued", "running", "passed", "failed"],
      game_status: ["building", "ready", "failed"],
      message_kind: ["text", "build"],
      message_role: ["user", "sailor"],
    },
  },
} as const
