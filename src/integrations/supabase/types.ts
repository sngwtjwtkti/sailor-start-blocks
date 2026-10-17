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
          created_at: string
          genre: string | null
          id: string
          liked: boolean
          manifest: Json
          owner_id: string
          prompt: string
          status: Database["public"]["Enums"]["game_status"]
          title: string
          updated_at: string
          version: number
        }
        Insert: {
          created_at?: string
          genre?: string | null
          id?: string
          liked?: boolean
          manifest?: Json
          owner_id?: string
          prompt: string
          status?: Database["public"]["Enums"]["game_status"]
          title?: string
          updated_at?: string
          version?: number
        }
        Update: {
          created_at?: string
          genre?: string | null
          id?: string
          liked?: boolean
          manifest?: Json
          owner_id?: string
          prompt?: string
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
    }
    Views: {
      [_ in never]: never
    }
    Functions: {
      [_ in never]: never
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
