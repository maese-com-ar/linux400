*> Generated paragraphs; main flow must return before this COPY.
SSTATE-CHECK.
    MOVE 0 TO SSTATE-STATUS
    IF SSTATE-SCHEMA NOT = SSTATE-EXPECTED-SCHEMA
        MOVE 5 TO SSTATE-STATUS
    END-IF.
SSTATE-INIT.
    MOVE LOW-VALUES TO SSTATE-RECORD
    MOVE SSTATE-EXPECTED-SCHEMA TO SSTATE-SCHEMA
    MOVE 0 TO SSTATE-STATUS SSTATE-LENGTH
    MOVE LOW-VALUES TO SSTATE-VALUE.
SSTATE-GET-COUNT.
    PERFORM SSTATE-CHECK
    IF SSTATE-STATUS = 0
        COMPUTE SSTATE-LENGTH =
            FUNCTION ORD(SSTATE-F-COUNT-LEN-LO) - 1 +
            256 * (FUNCTION ORD(SSTATE-F-COUNT-LEN-HI) - 1)
        END-COMPUTE
        IF SSTATE-LENGTH > SSTATE-F-COUNT-WIDTH
            MOVE 5 TO SSTATE-STATUS
        ELSE
            PERFORM VARYING SSTATE-INDEX FROM 1 BY 1
                UNTIL SSTATE-INDEX > SSTATE-F-COUNT-WIDTH
                    OR SSTATE-STATUS NOT = 0
                COMPUTE SSTATE-OCTET =
                    FUNCTION ORD(SSTATE-F-COUNT-TEXT(SSTATE-INDEX:1)) - 1
                END-COMPUTE
                IF SSTATE-INDEX <= SSTATE-LENGTH
                    IF SSTATE-OCTET < 32 OR SSTATE-OCTET > 126
                        MOVE 5 TO SSTATE-STATUS
                    END-IF
                ELSE
                    IF SSTATE-OCTET NOT = 0
                        MOVE 5 TO SSTATE-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF SSTATE-STATUS = 0
                MOVE LOW-VALUES TO SSTATE-VALUE
                IF SSTATE-LENGTH > 0
                    MOVE SSTATE-F-COUNT-TEXT(1:SSTATE-LENGTH)
                        TO SSTATE-VALUE(1:SSTATE-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
SSTATE-SET-COUNT.
    PERFORM SSTATE-CHECK
    IF SSTATE-STATUS = 0
        IF SSTATE-LENGTH > SSTATE-F-COUNT-WIDTH
            MOVE 4 TO SSTATE-STATUS
        ELSE
            PERFORM VARYING SSTATE-INDEX FROM 1 BY 1
                UNTIL SSTATE-INDEX > SSTATE-LENGTH
                    OR SSTATE-STATUS NOT = 0
                COMPUTE SSTATE-OCTET =
                    FUNCTION ORD(SSTATE-VALUE(SSTATE-INDEX:1)) - 1
                END-COMPUTE
                IF SSTATE-OCTET < 32 OR SSTATE-OCTET > 126
                    MOVE 5 TO SSTATE-STATUS
                END-IF
            END-PERFORM
            IF SSTATE-STATUS = 0
                MOVE LOW-VALUES TO SSTATE-F-COUNT-TEXT
                IF SSTATE-LENGTH > 0
                    MOVE SSTATE-VALUE(1:SSTATE-LENGTH)
                        TO SSTATE-F-COUNT-TEXT(1:SSTATE-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(SSTATE-LENGTH, 256) + 1)
                    TO SSTATE-F-COUNT-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(SSTATE-LENGTH / 256) + 1)
                    TO SSTATE-F-COUNT-LEN-HI
            END-IF
        END-IF
    END-IF.
SSTATE-GET-TOTAL.
    PERFORM SSTATE-CHECK
    IF SSTATE-STATUS = 0
        COMPUTE SSTATE-LENGTH =
            FUNCTION ORD(SSTATE-F-TOTAL-LEN-LO) - 1 +
            256 * (FUNCTION ORD(SSTATE-F-TOTAL-LEN-HI) - 1)
        END-COMPUTE
        IF SSTATE-LENGTH > SSTATE-F-TOTAL-WIDTH
            MOVE 5 TO SSTATE-STATUS
        ELSE
            PERFORM VARYING SSTATE-INDEX FROM 1 BY 1
                UNTIL SSTATE-INDEX > SSTATE-F-TOTAL-WIDTH
                    OR SSTATE-STATUS NOT = 0
                COMPUTE SSTATE-OCTET =
                    FUNCTION ORD(SSTATE-F-TOTAL-TEXT(SSTATE-INDEX:1)) - 1
                END-COMPUTE
                IF SSTATE-INDEX <= SSTATE-LENGTH
                    IF SSTATE-OCTET < 32 OR SSTATE-OCTET > 126
                        MOVE 5 TO SSTATE-STATUS
                    END-IF
                ELSE
                    IF SSTATE-OCTET NOT = 0
                        MOVE 5 TO SSTATE-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF SSTATE-STATUS = 0
                MOVE LOW-VALUES TO SSTATE-VALUE
                IF SSTATE-LENGTH > 0
                    MOVE SSTATE-F-TOTAL-TEXT(1:SSTATE-LENGTH)
                        TO SSTATE-VALUE(1:SSTATE-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
SSTATE-SET-TOTAL.
    PERFORM SSTATE-CHECK
    IF SSTATE-STATUS = 0
        IF SSTATE-LENGTH > SSTATE-F-TOTAL-WIDTH
            MOVE 4 TO SSTATE-STATUS
        ELSE
            PERFORM VARYING SSTATE-INDEX FROM 1 BY 1
                UNTIL SSTATE-INDEX > SSTATE-LENGTH
                    OR SSTATE-STATUS NOT = 0
                COMPUTE SSTATE-OCTET =
                    FUNCTION ORD(SSTATE-VALUE(SSTATE-INDEX:1)) - 1
                END-COMPUTE
                IF SSTATE-OCTET < 32 OR SSTATE-OCTET > 126
                    MOVE 5 TO SSTATE-STATUS
                END-IF
            END-PERFORM
            IF SSTATE-STATUS = 0
                MOVE LOW-VALUES TO SSTATE-F-TOTAL-TEXT
                IF SSTATE-LENGTH > 0
                    MOVE SSTATE-VALUE(1:SSTATE-LENGTH)
                        TO SSTATE-F-TOTAL-TEXT(1:SSTATE-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(SSTATE-LENGTH, 256) + 1)
                    TO SSTATE-F-TOTAL-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(SSTATE-LENGTH / 256) + 1)
                    TO SSTATE-F-TOTAL-LEN-HI
            END-IF
        END-IF
    END-IF.
